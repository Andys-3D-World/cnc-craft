//! BRETTER ZWISCHEN ZWEI SEITEN: ein Brett liegt oder steht zwischen einer linken und einer rechten Seite und steckt mit Zapfen in beiden.
//! Welt wie in kit.rs: die linke Seite beginnt bei x = 0, das Brett bei x = Dicke. In der Seite ist u = y und v = z.
use crate::flatkit::{area_of, rect, round_rect, soften, tidy, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

/// Dicke, ganzes Spiel und Ø des Fräsers (0 = Laser)
#[derive(Clone, Copy, Debug)]
pub struct Mat {
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
/// `up` = steht quer (sonst liegt es), `at` = vordere Unterkante (y, z), `size` = Höhe oder Tiefe
pub struct Board<'a> {
    pub name: &'static str,
    pub up: bool,
    pub at: XY,
    pub size: f64,
    pub holes: &'a [Multi],
    /// weitere Zapfen, zum Beispiel vorn und hinten
    pub more: &'a [Multi],
}
/// Brett, `wi` lang; seine Schlitze in den Seiten kommen zu `cuts`
pub fn board(wi: f64, b: &Board, m: Mat, cuts: &mut Vec<Multi>) -> Result<Piece, String> {
    let (t, s) = (m.t, b.size);
    let k = tabs(s, 70.0, t);
    let mut q = tenons([wi, 0.0], [wi, s], &k, t);
    q.extend(tenons([0.0, s], [0.0, 0.0], &k, t));
    q.extend(b.more.iter().cloned());
    let (y, z) = (b.at[0], b.at[1]);
    let (at, place) = if b.up { ([y + t / 2.0, z], Place::front([t, y + t, z])) } else { ([y, z + t / 2.0], Place::flat([t, y, z])) };
    cuts.extend(mortises(at, b.up, &k, t, m.play, m.tool));
    Ok(Piece::new(b.name, plate(with_tenons(rect(0.0, 0.0, wi, s), &q, m.tool)?, b.holes)?, vec![place]))
}
/// Höhe des Bogens zwischen den Füßen und die Höhe, ab der das unterste Brett sitzt
fn arch(t: f64) -> f64 {
    (0.5 * t).clamp(2.0, 4.0)
}
pub fn foot(t: f64) -> f64 {
    arch(t) + (0.9 * t).max(4.0)
}
/// zwei gleiche Seiten mit dem Umriss `ring`, unten ein flacher Bogen zwischen zwei Füßen
pub fn sides(name: &'static str, ring: Vec<XY>, wi: f64, m: Mat, mut cuts: Vec<Multi>) -> Result<Piece, String> {
    let b = crate::motifs::bounds(&ring);
    let deep = b[2] - b[0];
    let (leg, a) = ((0.2 * deep).max(2.5 * m.t), arch(m.t));
    if deep - 2.0 * leg > 20.0 {
        cuts.push(area_of(tidy(soften(&round_rect(b[0] + leg, b[1] - a, b[2] - leg, b[1] + a, a), 0.0, m.tool / 2.0))));
    }
    Ok(Piece::new(name, plate(area_of(ring), &cuts)?, vec![Place::side([0.0; 3]), Place::side([wi + m.t, 0.0, 0.0])]))
}
