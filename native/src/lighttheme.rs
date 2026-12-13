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
const PAIRS: [([u8; 3], [u8; 3]); 20] = [
    (rgb(0x17171c), rgb(0xeceef2)), // bg-app
    (rgb(0x1f1f26), rgb(0xffffff)), // bg-panel
    (rgb(0x26262f), rgb(0xf3f4f7)), // bg-panel-2
    (rgb(0x191920), rgb(0xffffff)), // bg-input
    (rgb(0x35353f), rgb(0xcfd2da)), // border
    (rgb(0x2a2a32), rgb(0xe2e4ea)), // border-subtle
    (rgb(0xe6e6ee), rgb(0x1d1d24)), // text
    (rgb(0x8d8d9c), rgb(0x5c5f6c)), // muted
    (rgb(0x5b5b6a), rgb(0x8a8d99)), // dim
    (rgb(0x6d4aff), rgb(0x5b38f0)), // accent
    (rgb(0x854aff), rgb(0x6d4aff)), // accent-hover
    (rgb(0x34d17b), rgb(0x12924f)), // success
    (rgb(0xffc043), rgb(0xb77400)), // warning
    (rgb(0xff5757), rgb(0xd43a3a)), // danger
    (rgb(0x37a6ff), rgb(0x1a7fd6)), // info
    (rgb(0x101014), rgb(0xe4e4ea)), // canvas
    (rgb(0x16161c), rgb(0xfbfbfd)), // bed
    (rgb(0x6d6d7c), rgb(0x6a6a78)), // label
    (rgb(0x0d0d11), rgb(0xffffff)), // Hinweis-Fläche
    (rgb(0x3a3a46), rgb(0xcfd2da)), // Hinweis-Rand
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
            r.fill = map(r.fill);
            stroke(&mut r.stroke);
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

/// Am Ende des Bildes: alles Gemalte umfärben
pub fn recolor(ctx: &egui::Context) {
    let mut ids: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    ids.push(LayerId::background());
    ids.sort_by_key(|l| (l.order as u8, l.id.value()));
    ids.dedup();
    ctx.graphics_mut(|g| {
        for l in ids {
            let Some(list) = g.get_mut(l) else { continue };
            let n = list.next_idx().0;
            for i in 0..n {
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
}
