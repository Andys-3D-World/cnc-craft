//! MATERIAL-PLATTE AUF DER ZEICHENFLÄCHE WIE IN DER APP (src-ui/lib.rs `set_stock` + Zeichnen, stock.ts drawStock):
//! verbrauchte Fläche rot schraffiert (Zelle für Zelle, Streifen (Spalte + Zeile) % 8 < 3 kräftiger), eine eigene Platte
//! leicht orange getönt und ihr Umriss gestrichelt, wenn sie kleiner/größer als der Arbeitsraum oder verschoben ist.
//! Gelesen wird die Platte des aktiven Betts (stockplate.rs, wie rpstock.rs), höchstens alle 1,5 s neu.
use crate::settings::Settings;
use crate::stockplate::{Options, Plate};
use crate::App;
use eframe::egui::{self, pos2, Color32, Rect, Stroke};
use std::cell::RefCell;
use std::time::{Duration, Instant};

const RELOAD: Duration = Duration::from_millis(1500);
const OUTLINE: Color32 = Color32::from_rgb(0xff, 0xb0, 0x20);

/// Bild der verbrauchten Zellen (Zeile 0 = unten) wie set_stock: RGBA, verbraucht = (255, 90, 60, 120 bzw. 50)
pub fn used_pixels(used: &[u8], cols: usize, rows: usize) -> Vec<u8> {
    let mut px = vec![0u8; cols * rows * 4];
    for r in 0..rows {
        for c in 0..cols {
            if used.get(r * cols + c).copied().unwrap_or(0) == 0 {
                continue;
            }
            let o = (r * cols + c) * 4;
            px[o..o + 4].copy_from_slice(&[255, 90, 60, if (c + r) % 8 < 3 { 120 } else { 50 }]);
        }
    }
    px
}

struct Shown {
    at: Instant,
    key: String,
    plate: Option<Plate>,
    show_used: bool,
    tex: Option<egui::TextureHandle>,
}
thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

impl App {
    /// unter den Formen malen (shell.rs canvas)
    pub(crate) fn stock_overlay(&self, ctx: &egui::Context, p: &egui::Painter, vr: Rect) {
        let mode = self.project.machine_mode(self.project.active);
        if !matches!(mode, "mill" | "laser" | "plasma") {
            return;
        }
        let (bed, bed_mm) = (self.project.active, self.project.bed);
        let key = format!("{}|{bed}|{:?}", mode, bed_mm);
        SHOWN.with(|s| {
            let mut s = s.borrow_mut();
            let fresh = s.as_ref().is_some_and(|x| x.key == key && x.at.elapsed() < RELOAD);
            if !fresh {
                let st = Settings::load();
                let plate = Plate::load(&st, mode, bed, bed_mm);
                let show_used = Options::load(&st).show && plate.as_ref().is_some_and(Plate::has_used);
                // Bild nur neu, wenn sich die Zellen geändert haben
                let same = s.as_ref().is_some_and(|x| x.plate.as_ref().map(|q| (&q.used, q.cols)) == plate.as_ref().map(|q| (&q.used, q.cols)) && x.show_used == show_used);
                let tex = if same {
                    s.as_mut().and_then(|x| x.tex.take())
                } else if let Some(pl) = plate.as_ref().filter(|q| show_used && q.cols > 0 && q.rows > 0 && q.used.len() >= q.cols * q.rows) {
                    let img = egui::ColorImage::from_rgba_unmultiplied([pl.cols, pl.rows], &used_pixels(&pl.used, pl.cols, pl.rows));
                    Some(ctx.load_texture("nat-stock-used", img, egui::TextureOptions::NEAREST))
                } else {
                    None
                };
                *s = Some(Shown { at: Instant::now(), key: key.clone(), plate, show_used, tex });
            }
            let Some(sh) = s.as_ref() else { return };
            let Some(pl) = &sh.plate else { return };
            let k = crate::project::MM_TO_PX as f32;
            let scr = |x: f64, y: f64| self.view.to_screen(vr, x as f32 * k, y as f32 * k);
            // vier Ecken über to_screen: im Entwurf in 3D (design3d.rs) liegt die Platte schräg
            let quad = |x0: f64, y0: f64, x1: f64, y1: f64| [scr(x0, y0), scr(x1, y0), scr(x1, y1), scr(x0, y1)];
            if let Some(t) = &sh.tex {
                let q = quad(pl.x, pl.y, pl.x + pl.cols as f64 * pl.cell, pl.y + pl.rows as f64 * pl.cell);
                // Ecke (x0, y0) liegt unten auf dem Bildschirm und gehört zu Zeile 0 = oberste Bildzeile (v = 0) – Issue #33
                let uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
                let mut m = egui::Mesh::with_texture(t.id());
                for (c, u) in q.iter().zip(uv) {
                    m.vertices.push(egui::epaint::Vertex { pos: *c, uv: u, color: Color32::WHITE });
                }
                m.indices.extend([0, 1, 2, 0, 2, 3]);
                p.add(egui::Shape::mesh(m));
            }
            let outline = pl.x != 0.0 || pl.y != 0.0 || (pl.w - bed_mm[0]).abs() > 0.01 || (pl.h - bed_mm[1]).abs() > 0.01;
            if outline {
                let q = quad(pl.x, pl.y, pl.x + pl.w, pl.y + pl.h);
                if pl.own {
                    p.add(egui::Shape::convex_polygon(q.to_vec(), Color32::from_rgba_unmultiplied(255, 176, 32, 18), Stroke::NONE));
                }
                let st = Stroke::new(1.2, OUTLINE);
                for i in 0..4 {
                    p.extend(egui::Shape::dashed_line(&[q[i], q[(i + 1) % 4]], st, 6.0, 4.0));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hatching_like_set_stock() {
        let used = [1, 0, 1, 1, 0, 0];
        let px = used_pixels(&used, 3, 2);
        assert_eq!(&px[0..4], &[255, 90, 60, 120]);
        assert_eq!(&px[4..8], &[0, 0, 0, 0]);
        // Spalte 0, Zeile 1: (0 + 1) % 8 < 3 → kräftig
        assert_eq!(&px[12..16], &[255, 90, 60, 120]);
        let wide: Vec<u8> = vec![1; 10];
        let px = used_pixels(&wide, 10, 1);
        assert_eq!(px[3 * 4 + 3], 50);
        assert_eq!(px[8 * 4 + 3], 120);
    }
}
