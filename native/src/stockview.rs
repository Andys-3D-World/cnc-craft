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
        let mode = self.project.bed_mode(self.project.active);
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
            if let Some(t) = &sh.tex {
                let r = Rect::from_two_pos(scr(pl.x, pl.y), scr(pl.x + pl.cols as f64 * pl.cell, pl.y + pl.rows as f64 * pl.cell));
                // Zeile 0 des Bilds = unten
                p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0)), Color32::WHITE);
            }
            let outline = pl.x != 0.0 || pl.y != 0.0 || (pl.w - bed_mm[0]).abs() > 0.01 || (pl.h - bed_mm[1]).abs() > 0.01;
            if outline {
                let r = Rect::from_two_pos(scr(pl.x, pl.y), scr(pl.x + pl.w, pl.y + pl.h));
                if pl.own {
                    p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 176, 32, 18));
                }
                let st = Stroke::new(1.2, OUTLINE);
                for (a, b) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
                    p.extend(egui::Shape::dashed_line(&[a, b], st, 6.0, 4.0));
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
