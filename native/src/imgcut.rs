//! BILDER BEIM TEILEN ZUSCHNEIDEN: Kacheln (run_tiles in src-ui/edcmd.rs) und „Großes Teil teilen“ (crop_images in
//! src-ui/splitjob.rs, cropImage in src/raster/imageShape.ts). Lage und Ausschnitt rechnet core/src/imgextra.rs wie in der
//! App, die Bildpunkte schneidet imgtools.rs. Lässt sich ein Bild nicht lesen, bleibt es ganz.
use crate::editcmd::Msg;
use crate::imgtools::{decode_src, piece, split, uvs};
use crate::shapes::Pt;
use serde_json::{json, Value};

/// cropImage: Bild auf einen Rahmen (Welt-Pixel) zuschneiden. None = liegt ganz außen oder Bild nicht lesbar
pub fn crop_to(s: &Value, bx: [f64; 4], id: String) -> Option<Value> {
    let c = crate::imgextra::geo(&json!({ "op": "crop", "points": s.get("points")?, "minX": bx[0], "minY": bx[1], "maxX": bx[2], "maxY": bx[3] })).ok()?;
    let n = |k: &str| c[k].as_f64();
    let pix = decode_src(s["img"]["src"].as_str()?)?;
    piece(s, (pix.w, pix.h), (n("u0")?, n("u1")?), (n("v0")?, n("v1")?), Some(&pix), id)
}

/// Bilder eines Stücks (crop_images): `cropMm` auswerten und wegnehmen
pub fn crop_piece_images(list: &mut [Value], seed: &mut u64) {
    for s in list {
        let Some(b) = s.as_object_mut().and_then(|o| o.shift_remove("cropMm")).filter(|b| b.is_object()) else { continue };
        let n = |k: &str| b[k].as_f64().unwrap_or(f64::NAN) * crate::project::MM_TO_PX;
        if let Some(cut) = crop_to(s, [n("minX"), n("minY"), n("maxX"), n("maxY")], crate::edit::new_id(seed)) {
            *s = cut;
        }
    }
}

/// Bilder an den Kachelgrenzen teilen (nur nicht gedrehte; gedrehte bleiben ganz in der Kachel ihrer Mitte). `tiles` =
/// Kacheln mit ihrem Rahmen (x0, y0, x1, y1), die Stücke kommen in die Liste ihrer Kachel
pub fn images_into_tiles(images: &[Value], tiles: &mut [(Value, Vec<Value>)], seed: &mut u64) -> Vec<Msg> {
    let mut msgs = Vec::new();
    let n = |v: &Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    for im in images {
        let p = |i: usize| Pt { x: n(&im["points"][i], "x"), y: n(&im["points"][i], "y") };
        let (p0, p1, p3) = (p(0), p(1), p(3));
        let mut pieces = vec![im.clone()];
        if (p1.y - p0.y).abs() < 1e-6 && (p3.x - p0.x).abs() < 1e-6 {
            let cut = |q: Vec<Pt>, k: &str| uvs(im, &q).map(|l| l.iter().map(|v| n(v, k)).collect::<Vec<f64>>());
            let cu = cut(tiles.iter().map(|(t, _)| Pt { x: n(t, "x0"), y: p0.y }).collect(), "u");
            let cv = cut(tiles.iter().map(|(t, _)| Pt { x: p0.x, y: n(t, "y0") }).collect(), "v");
            let pix = im["img"]["src"].as_str().and_then(decode_src);
            match (cu, cv, pix) {
                (Some(cu), Some(cv), Some(pix)) => {
                    if let Some(l) = split(im, cu, cv, &pix, || crate::edit::new_id(seed)) {
                        pieces = l;
                    }
                }
                _ => msgs.push(Msg::new("nat.img.broken")),
            }
        } else {
            msgs.push(Msg::new("tile.imageRotated"));
        }
        for pc in pieces {
            let mid = |k: &str| (0..4).map(|i| n(&pc["points"][i], k)).sum::<f64>() / 4.0;
            let (cx, cy) = (mid("x"), mid("y"));
            let inside = |t: &Value| cx >= n(t, "x0") - 1e-6 && cx <= n(t, "x1") + 1e-6 && cy >= n(t, "y0") - 1e-6 && cy <= n(t, "y1") + 1e-6;
            let at = tiles.iter().position(|(t, _)| inside(t)).unwrap_or(0);
            if let Some((_, l)) = tiles.get_mut(at) {
                l.push(pc);
            }
        }
    }
    msgs
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::picture::{self, Rgba};

    /// Bild 40 × 20 Punkte auf 400 × 200 Welt-Pixel: links schwarz, rechts weiß
    pub(crate) fn image(id: &str) -> Value {
        let mut px = Vec::new();
        for _ in 0..20 {
            for x in 0..40 {
                let g = if x < 20 { 0 } else { 255 };
                px.extend([g, g, g, 255]);
            }
        }
        let src = picture::data_url(&Rgba { w: 40, h: 20, px });
        json!({ "id": id, "type": "image", "x": 0, "y": 0, "w": 400, "h": 200, "img": { "src": src, "pw": 40, "ph": 20 },
            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 400.0, "y": 0.0 }, { "x": 400.0, "y": 200.0 }, { "x": 0.0, "y": 200.0 }] })
    }
    fn tile(x0: f64, x1: f64) -> (Value, Vec<Value>) {
        (json!({ "x0": x0, "y0": 0.0, "x1": x1, "y1": 200.0 }), vec![])
    }

    #[test]
    fn straight_images_are_cut_at_the_tile_borders() {
        let mut t = vec![tile(0.0, 100.0), tile(100.0, 400.0)];
        assert!(images_into_tiles(&[image("i")], &mut t, &mut 1).is_empty());
        assert_eq!((t[0].1.len(), t[1].1.len()), (1, 1));
        assert_eq!(t[0].1[0]["points"][1]["x"].as_f64(), Some(100.0));
        assert_eq!((t[0].1[0]["img"]["pw"].as_f64(), t[1].1[0]["img"]["pw"].as_f64()), (Some(10.0), Some(30.0)));
        let p = decode_src(t[1].1[0]["img"]["src"].as_str().unwrap()).unwrap();
        assert_eq!((p.px[0], p.px[4 * 10]), (0, 255));
    }

    #[test]
    fn turned_images_stay_whole() {
        let mut im = image("i");
        im["points"] = json!([{ "x": 0.0, "y": 0.0 }, { "x": 400.0, "y": 40.0 }, { "x": 380.0, "y": 240.0 }, { "x": -20.0, "y": 200.0 }]);
        let mut t = vec![tile(0.0, 100.0), tile(100.0, 400.0)];
        let m = images_into_tiles(&[im.clone()], &mut t, &mut 1);
        assert_eq!(m[0].key, "tile.imageRotated");
        assert_eq!((t[0].1.len(), &t[1].1[0]), (0, &im));
    }

    #[test]
    fn pieces_of_a_large_part_get_only_their_share() {
        let mut im = image("i");
        im["cropMm"] = json!({ "minX": -5.0, "minY": 0.0, "maxX": 50.0, "maxY": 100.0 });
        let mut broken = image("j");
        broken["img"]["src"] = json!("data:image/png;base64,AAAA");
        broken["cropMm"] = im["cropMm"].clone();
        let mut l = vec![im, broken];
        crop_piece_images(&mut l, &mut 1);
        assert_eq!((l[0]["points"][1]["x"].as_f64(), l[0]["img"]["pw"].as_f64()), (Some(100.0), Some(10.0)));
        assert_eq!(l[1]["points"][1]["x"].as_f64(), Some(400.0));
        assert!(l.iter().all(|s| s.get("cropMm").is_none()));
    }
}
