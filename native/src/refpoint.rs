//! BEZUGSPUNKT: neun Punkte (Ecken, Seitenmitten, Mitte) neben den Feldern für Lage und Größe. X und Y meinen den gewählten
//! Punkt; beim Ändern der Größe und beim Drehen bleibt er stehen. Ab Werk die Mitte. Gemerkt mit den Werkzeug-Werten.
use crate::rpsect;
use crate::theme::{self, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Rect, Sense, Stroke, StrokeKind};

pub const MIDDLE: usize = 4;
/// Abstand der Punkte und Rand um das Feld
const STEP: f32 = 15.0;
const PAD: f32 = 8.0;

/// Anteil von links und von unten (das Bett zählt nach oben, die Punkte nach unten)
pub fn at(n: usize) -> [f64; 2] {
    let n = n.min(8);
    [(n % 3) as f64 / 2.0, 1.0 - (n / 3) as f64 / 2.0]
}
fn pick(v: f64, keys: [&'static str; 3]) -> &'static str {
    keys[if v < 0.25 { 0 } else if v > 0.75 { 2 } else { 1 }]
}
pub fn label_x(at: [f64; 2]) -> &'static str {
    pick(at[0], ["rp.leftX", "rp.centerX", "rp.rightX"])
}
pub fn label_y(at: [f64; 2]) -> &'static str {
    pick(at[1], ["rp.bottomY", "rp.centerY", "rp.topY"])
}

impl App {
    /// Zeile „Bezugspunkt“: Name und gewählter Punkt links, das Feld mit neun Punkten rechts
    pub(crate) fn ref_row(&mut self, ui: &mut egui::Ui) {
        let side = 2.0 * (STEP + PAD);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), side), Sense::hover());
        let cur = self.dt.opts.ref_point.min(8);
        let field = Rect::from_min_size(pos2(row.max.x - side, row.min.y), vec2(side, side));
        let p = ui.painter().clone();
        let left = Rect::from_min_max(row.min, pos2(field.min.x - 6.0, row.max.y));
        let l = ui.interact(left, ui.scope_id().with("ref-label"), Sense::hover());
        let a = p.layout(self.tx.t("rp.ref"), theme::font(rpsect::ROW, W::Regular), theme::TEXT, left.width());
        let b = p.layout(self.tx.t(&format!("rp.ref.{cur}")), theme::font(9.5, W::Regular), theme::MUTED, left.width());
        let y = row.center().y - (a.size().y + b.size().y + 2.0) / 2.0;
        let dy = a.size().y + 2.0;
        p.galley(pos2(left.min.x, y), a, theme::TEXT);
        p.galley(pos2(left.min.x, y + dy), b, theme::MUTED);
        l.on_hover_text(self.tx.t("rp.refTip"));
        p.rect(field, 5, theme::BG_INPUT, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
        p.rect_stroke(field.shrink(PAD), 0, Stroke::new(1.0, theme::BORDER), StrokeKind::Middle);
        for n in 0..9 {
            let c = field.min + vec2(PAD + (n % 3) as f32 * STEP, PAD + (n / 3) as f32 * STEP);
            // kein Halt für die Tab-Taste: die springt von Zahl zu Zahl
            let r = ui.interact(Rect::from_center_size(c, vec2(STEP, STEP)), ui.scope_id().with(("ref", n)), Sense::CLICK);
            let name = self.tx.t(&format!("rp.ref.{n}"));
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, n == cur, &name));
            let (size, col) = if n == cur { (9.0, theme::ACCENT) } else if r.hovered() { (8.0, theme::TEXT) } else { (6.0, theme::MUTED) };
            p.rect_filled(Rect::from_center_size(c, vec2(size, size)), 1, col);
            if r.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && n != cur {
                self.dt.opts.ref_point = n;
                self.dt_save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::livevars::{self, Var};
    use crate::project::Project;
    use serde_json::json;

    fn one() -> (Project, Editor) {
        let mut p = Project::empty();
        *p.shapes_mut() = vec![json!({ "id": "a", "type": "rect", "x": 20.0, "y": 40.0, "w": 80.0, "h": 40.0, "millingMode": "outside", "millingDepth": -2 })];
        let mut e = Editor::new(1);
        e.sel.insert(0);
        (p, e)
    }
    /// links, unten, rechts, oben in mm
    fn edges(p: &Project, e: &Editor) -> [f64; 4] {
        let b = e.bounds(p).unwrap();
        [b.min_x, b.min_y, b.max_x, b.max_y].map(|v| (v / 2.0 * 1e6).round() / 1e6)
    }

    #[test]
    fn nine_points() {
        assert_eq!((at(0), at(MIDDLE), at(6), at(8)), ([0.0, 1.0], [0.5, 0.5], [0.0, 0.0], [1.0, 0.0]));
        assert_eq!((label_x(at(6)), label_y(at(6))), ("rp.leftX", "rp.bottomY"));
        assert_eq!((label_x(at(2)), label_y(at(2))), ("rp.rightX", "rp.topY"));
        assert_eq!((label_x(at(4)), label_y(at(4))), ("rp.centerX", "rp.centerY"));
    }

    #[test]
    fn position_and_size_hold_the_point() {
        // 40 × 20 mm von (10, 20) bis (50, 40)
        for (n, moved, sized) in [
            (6, [0.0, 0.0, 40.0, 20.0], [0.0, 0.0, 10.0, 5.0]),
            (2, [-40.0, -20.0, 0.0, 0.0], [-10.0, -5.0, 0.0, 0.0]),
            (4, [-20.0, -10.0, 20.0, 10.0], [-5.0, -2.5, 5.0, 2.5]),
        ] {
            let (mut p, mut e) = one();
            e.set_pos(&mut p, at(n), Some(0.0), Some(0.0));
            assert_eq!(edges(&p, &e), moved, "{n}");
            e.set_size(&mut p, at(n), Some(10.0), None, true);
            assert_eq!(edges(&p, &e), sized, "{n}");
        }
    }

    #[test]
    fn a_quarter_turn_around_a_corner() {
        let (mut p, mut e) = one();
        e.rotate_by(&mut p, at(6), 90.0);
        assert_eq!(edges(&p, &e), [-10.0, 20.0, 10.0, 60.0]);
    }

    #[test]
    fn a_formula_keeps_its_point() {
        let (mut p, mut e) = one();
        let set = |e: &mut Editor, p: &mut Project, v: &str| e.set_vars(p, &[Var { name: "a".into(), expr: v.into() }], None);
        set(&mut e, &mut p, "5");
        e.bind(&mut p, at(8), "x", "a*10", false).unwrap();
        e.bind(&mut p, at(8), "w", "a*2", false).unwrap();
        // rechte Kante auf 50, Breite 10 nach links
        assert_eq!(edges(&p, &e), [40.0, 20.0, 50.0, 40.0]);
        set(&mut e, &mut p, "6");
        assert_eq!(edges(&p, &e), [48.0, 20.0, 60.0, 40.0]);
        let get = |n: usize| livevars::of_sel(p.shapes(), &e.sel, at(n), "x");
        assert_eq!((get(8), get(4)), (Some("a*10".into()), None));
        // an der Mitte steht nichts Zusätzliches in der Datei
        let (mut p, mut e) = one();
        set(&mut e, &mut p, "5");
        e.bind(&mut p, at(4), "x", "a", false).unwrap();
        assert_eq!(p.shapes()[0]["fx"], json!({ "x": "a" }));
    }

    #[test]
    fn texts_exist_in_every_language() {
        let mut keys: Vec<String> = ["rp.ref", "rp.refTip", "rp.leftX", "rp.rightX", "rp.topY", "rp.bottomY"].map(String::from).to_vec();
        keys.extend((0..9).map(|n| format!("rp.ref.{n}")));
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in &keys {
                assert!(tx.has(k), "{lang} {k}");
            }
        }
    }
}
