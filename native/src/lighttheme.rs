//! HELLES THEMA WIE IN DER APP – Farben aus src/styles.css (`:root[data-theme="light"]`) und canvasColors in
//! src/theme.ts; Schlüssel `cnc_craft_theme` ("dark" | "light", ab Werk dunkel). Der Knopf mit der Sonne schaltet um.
//! Das Probestück malt überall mit den festen dunklen Farben aus theme.rs; im hellen Thema werden am Ende jedes Bildes
//! alle gemalten Formen umgefärbt: jede Farbe des dunklen Themas wird zu ihrer hellen Partnerin (gleiche Durchsichtigkeit),
//! weiße Hauchfarben (Raster, Überfahren) werden schwarz, andere Grautöne werden in der Helligkeit gespiegelt.
//! Bunte Farben (Bahnen, Warnungen außerhalb der Tabelle) bleiben. Die Linien der Zeichnung (Grafikkarte) bleiben auch.
use eframe::egui::{self, epaint, Color32, LayerId};

pub const KEY: &str = "cnc_craft_theme";

const fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// dunkle Farbe → helle Farbe (Paare aus styles.css)
const PAIRS: [([u8; 3], [u8; 3]); 29] = [
    (rgb(0x17171c), rgb(0xeceef2)), // bg-app
    (rgb(0x1f1f26), rgb(0xffffff)), // bg-panel
    (rgb(0x26262f), rgb(0xf3f4f7)), // bg-panel-2
    (rgb(0x191920), rgb(0xffffff)), // bg-input
    (rgb(0x3c3c48), rgb(0xcfd2da)), // border
    (rgb(0x2a2a32), rgb(0xe2e4ea)), // border-subtle
    (rgb(0xe6e6ee), rgb(0x1d1d24)), // text
    (rgb(0xa3a3b2), rgb(0x565966)), // muted
    (rgb(0x808090), rgb(0x737685)), // dim
    (rgb(0x6d4aff), rgb(0x5b38f0)), // accent
    (rgb(0x854aff), rgb(0x6d4aff)), // accent-hover
    (rgb(0x34d17b), rgb(0x12924f)), // success
    (rgb(0xffc043), rgb(0xb77400)), // warning
    (rgb(0xff5757), rgb(0xd43a3a)), // danger
    (rgb(0x37a6ff), rgb(0x1a7fd6)), // info
    (rgb(0x101014), rgb(0xe4e4ea)), // canvas
    (rgb(0x16161c), rgb(0xfbfbfd)), // bed
    (rgb(0x6d6d7c), rgb(0x6a6a78)), // label
    (rgb(0xc9ced6), rgb(0x5c5f6c)), // Beschriftung auf den Platten (gens/look.rs, BOX_LABEL)
    (rgb(0x0d0d11), rgb(0xffffff)), // Hinweis-Fläche
    (rgb(0x3a3a46), rgb(0xcfd2da)), // Hinweis-Rand, Schiene der Schieber
    (rgb(0x4a4a58), rgb(0xb4b8c4)), // Schalter aus
    (rgb(0x30303b), rgb(0xe9ebf0)), // Knopf unter der Maus
    (rgb(0xffd000), rgb(0xc98500)), // Vorschau der Kurven-Werkzeuge
    // Farben der G-Code-Zeilen (simtab.rs): auf Weiß dunkler, sonst kaum zu lesen
    (rgb(0x6fb7ff), rgb(0x1769bd)), // G1 …
    (rgb(0xd58bff), rgb(0x8b3fd1)), // M …
    (rgb(0x7fd6c2), rgb(0x14806c)), // I J R
    (rgb(0x8fd66b), rgb(0x3c8420)), // F S
    (rgb(0xffe58a), rgb(0x7d5c00)), // aktuelle Zeile
];

fn close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

/// Nur Farben aus der Tabelle (für Bilder und Symbole: deren Weiß bleibt weiß)
fn map_exact(c: Color32) -> Option<Color32> {
    if c.a() == 0 || c == Color32::PLACEHOLDER {
        return None;
    }
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let tol = if a < 255 { 4 } else { 0 };
    PAIRS.iter().find(|(d, _)| close(*d, [r, g, b], tol)).map(|(_, l)| Color32::from_rgba_unmultiplied(l[0], l[1], l[2], a))
}

/// Eine Farbe ins helle Thema
pub fn map(c: Color32) -> Color32 {
    if c.a() == 0 || c == Color32::PLACEHOLDER {
        return c;
    }
    if let Some(m) = map_exact(c) {
        return m;
    }
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let (hi, lo) = (r.max(g).max(b) as i32, r.min(g).min(b) as i32);
    // Weiß mit wenig Deckkraft (Raster, Überfahren, Trennlinien) → Schwarz mit gleicher Deckkraft
    if lo >= 200 && a < 255 {
        return Color32::from_rgba_unmultiplied(0, 0, 0, a);
    }
    // Schwarz mit Deckkraft (Schatten, Abdunkeln) bleibt, aber schwächer
    if hi <= 16 && a < 255 {
        return Color32::from_rgba_unmultiplied(0, 0, 0, (a as f32 * 0.5) as u8);
    }
    // andere dunkle Grautöne: Helligkeit spiegeln (helles Grau und Weiß bleiben, z. B. Haken auf Akzentfarbe)
    if hi - lo <= 24 && hi < 100 && a == 255 {
        let k = |v: u8| 255 - (v as i32 * 9 / 10) as u8;
        return Color32::from_rgb(k(r), k(g), k(b));
    }
    c
}

/// Schiene eines Schiebereglers: hat die Farbe der Eingabefelder ohne Rand, auf Weiß wäre sie unsichtbar
const RAIL: [u8; 3] = rgb(0xcfd2da);
fn is_rail(r: &epaint::RectShape) -> bool {
    let [a, b, c, o] = r.fill.to_srgba_unmultiplied();
    // gesperrt = durchsichtig gemalt, die Farbe ist dann gerundet
    o > 0 && close([a, b, c], rgb(0x191920), if o < 255 { 4 } else { 0 }) && r.stroke.is_empty() && r.rect.height() <= 9.0 && r.rect.width() >= 30.0
}

fn many_colors(g: &egui::Galley) -> bool {
    let s = &g.job.sections;
    // markierter Text in einem Feld ist weiß auf Akzentfarbe, der Rest nicht
    (s.len() > 1 && s.iter().any(|x| x.format.color != s[0].format.color)) || g.rows.iter().any(|r| r.row.visuals.mesh.vertices.iter().any(|v| v.color == crate::theme::ON_ACCENT))
}

/// Was dunkel bleibt (Anschlussbild): Ebene und Bereich der gemalten Formen
type Kept = Vec<(LayerId, usize, usize)>;
fn kept_id() -> egui::Id {
    egui::Id::unique("light-kept")
}

/// Wo die nächste Form dieser Ebene hinkommt (Anfang für `keep`)
pub fn mark(ctx: &egui::Context, layer: LayerId) -> usize {
    ctx.graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0))
}

/// Alles, was seit `from` in dieser Ebene gemalt wurde, behält im hellen Thema seine Farben
pub fn keep(ctx: &egui::Context, layer: LayerId, from: usize) {
    let to = mark(ctx, layer);
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Kept>(kept_id()).push((layer, from, to)));
}

/// Am Ende jedes Bildes: im hellen Thema umfärben
pub fn finish(ctx: &egui::Context, light: bool) {
    let kept = ctx.data_mut(|d| d.remove_temp::<Kept>(kept_id())).unwrap_or_default();
    if light {
        recolor(ctx, &kept);
    }
}

fn stroke(s: &mut epaint::Stroke) {
    s.color = map(s.color);
}

fn shape(s: &mut egui::Shape) {
    use egui::Shape as S;
    match s {
        S::Vec(v) => v.iter_mut().for_each(shape),
        S::Circle(c) => {
            c.fill = map(c.fill);
            stroke(&mut c.stroke);
        }
        S::Ellipse(e) => {
            e.fill = map(e.fill);
            stroke(&mut e.stroke);
        }
        S::LineSegment { stroke: st, .. } => stroke(st),
        S::Path(p) => {
            p.fill = map(p.fill);
            if let epaint::ColorMode::Solid(c) = &mut p.stroke.color {
                *c = map(*c);
            }
        }
        S::Band(b) => {
            b.fill = map(b.fill);
            stroke(&mut b.stroke);
        }
        S::Rect(r) => {
            r.fill = if is_rail(r) { Color32::from_rgba_unmultiplied(RAIL[0], RAIL[1], RAIL[2], r.fill.a()) } else { map(r.fill) };
            // Rand eines aktiven Felds: weiß auf Weiß wäre unsichtbar
            if r.stroke.color == crate::theme::ON_ACCENT {
                r.stroke.color = crate::theme::ACCENT;
            }
            stroke(&mut r.stroke);
        }
        S::Text(t) if many_colors(&t.galley) && t.override_text_color.is_none() => {
            // mehrere Farben in einer Zeile (G-Code): jede für sich umfärben
            let g = std::sync::Arc::make_mut(&mut t.galley);
            for row in &mut g.rows {
                for v in &mut std::sync::Arc::make_mut(&mut row.row).visuals.mesh.vertices {
                    v.color = map(v.color);
                }
            }
            t.fallback_color = map(t.fallback_color);
            stroke(&mut t.underline);
        }
        S::Text(t) => {
            let base = t.override_text_color.unwrap_or_else(|| {
                let c = t.galley.job.sections.first().map(|s| s.format.color).unwrap_or(Color32::PLACEHOLDER);
                if c == Color32::PLACEHOLDER {
                    t.fallback_color
                } else {
                    c
                }
            });
            let m = map(base);
            if m != base {
                t.override_text_color = Some(m);
            }
            t.fallback_color = map(t.fallback_color);
            stroke(&mut t.underline);
        }
        S::Mesh(m) => {
            // Schrift-Atlas: wie Formen; eigene Bilder und Symbole: nur Farben aus der Tabelle (Bilder bleiben, wie sie sind)
            let plain = m.texture_id == egui::TextureId::default();
            let mm = std::sync::Arc::make_mut(m);
            for v in mm.vertices.iter_mut() {
                v.color = if plain { map(v.color) } else { map_exact(v.color).unwrap_or(v.color) };
            }
        }
        S::QuadraticBezier(q) => {
            q.fill = map(q.fill);
            if let epaint::ColorMode::Solid(c) = &mut q.stroke.color {
                *c = map(*c);
            }
        }
        S::CubicBezier(q) => {
            q.fill = map(q.fill);
            if let epaint::ColorMode::Solid(c) = &mut q.stroke.color {
                *c = map(*c);
            }
        }
        S::Noop | S::Callback(_) | S::Clear(_) => {}
    }
}

/// Alles Gemalte umfärben, außer `kept`
fn recolor(ctx: &egui::Context, kept: &Kept) {
    let mut ids: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    ids.push(LayerId::background());
    ids.sort_by_key(|l| (l.order as u8, l.id.value()));
    ids.dedup();
    ctx.graphics_mut(|g| {
        for l in ids {
            let Some(list) = g.get_mut(l) else { continue };
            let n = list.next_idx().0;
            for i in (0..n).filter(|i| !kept.iter().any(|(k, a, b)| *k == l && (*a..*b).contains(i))) {
                list.mutate_shape(egui::layers::ShapeIdx(i), |c| shape(&mut c.shape));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    #[test]
    fn colors_like_the_light_theme() {
        assert_eq!(map(theme::BG_PANEL), Color32::WHITE);
        assert_eq!(map(theme::TEXT), Color32::from_rgb(0x1d, 0x1d, 0x24));
        assert_eq!(map(theme::ACCENT), Color32::from_rgb(0x5b, 0x38, 0xf0));
        assert_eq!(map(theme::CANVAS_BED), Color32::from_rgb(0xfb, 0xfb, 0xfd));
        assert_eq!(map(theme::GRID_MINOR).to_srgba_unmultiplied(), [0, 0, 0, 9]);
        assert_eq!(map(Color32::TRANSPARENT), Color32::TRANSPARENT);
        // bunte Bahnfarben bleiben
        let orange = Color32::from_rgb(0xf0, 0x8c, 0x00);
        assert_eq!(map(orange), orange);
        assert_eq!(map(Color32::WHITE), Color32::WHITE);
        assert_eq!(map(Color32::from_rgb(0x30, 0x30, 0x38)), Color32::from_rgb(212, 212, 205));
        // durchsichtige Akzentfarbe behält die Deckkraft
        let glow = map(theme::ACCENT_GLOW).to_srgba_unmultiplied();
        assert_eq!(glow[3], 89);
    }

    #[test]
    fn selected_text_is_white_and_the_focus_frame_is_visible() {
        use crate::theme::ON_ACCENT;
        assert_eq!(map(ON_ACCENT), ON_ACCENT);
        let mut s = egui::Shape::Rect(epaint::RectShape::stroke(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 24.0)), 5.0, egui::Stroke::new(1.0, ON_ACCENT), egui::StrokeKind::Inside));
        shape(&mut s);
        let egui::Shape::Rect(r) = s else { panic!() };
        assert_eq!(r.stroke.color, map(theme::ACCENT));
    }

    #[test]
    fn kept_shapes_stay_dark() {
        let ctx = egui::Context::default();
        let layer = LayerId::background();
        let r = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(9.0, 9.0));
        let fills = |light: bool| {
            let mut out = vec![];
            let _ = ctx.run_ui(Default::default(), |ui| {
                let ctx = ui.ctx().clone();
                let p = ctx.layer_painter(layer);
                let first = p.rect_filled(r, 0, theme::BG_PANEL);
                let from = mark(&ctx, layer);
                p.rect_filled(r, 0, theme::BG_PANEL);
                keep(&ctx, layer, from);
                p.rect_filled(r, 0, theme::BG_PANEL);
                finish(&ctx, light);
                ctx.graphics_mut(|g| {
                    let l = g.entry(layer);
                    for i in 0..3 {
                        l.mutate_shape(egui::layers::ShapeIdx(first.0 + i), |c| {
                            if let egui::Shape::Rect(r) = &c.shape {
                                out.push(r.fill);
                            }
                        });
                    }
                });
            });
            out
        };
        let (dark, white) = (theme::BG_PANEL, Color32::WHITE);
        assert_eq!(fills(false), [dark; 3]);
        assert_eq!(fills(true), [white, dark, white]);
    }

    #[test]
    fn slider_rail_stays_visible() {
        let rect = |h: f32, fill| epaint::RectShape::filled(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, h)), 2.0, fill);
        let fill = |r: epaint::RectShape| {
            let mut s = egui::Shape::Rect(r);
            shape(&mut s);
            let egui::Shape::Rect(r) = s else { panic!() };
            r.fill
        };
        let rail = Color32::from_rgb(RAIL[0], RAIL[1], RAIL[2]);
        assert_eq!(fill(rect(8.0, theme::BG_INPUT)), rail);
        assert_eq!(fill(rect(8.0, theme::BG_INPUT.gamma_multiply(0.5))).a(), 128);
        assert_eq!(fill(rect(24.0, theme::BG_INPUT)), map(theme::BG_INPUT));
        assert_eq!(fill(rect(8.0, theme::ACCENT)), map(theme::ACCENT));
    }
}
