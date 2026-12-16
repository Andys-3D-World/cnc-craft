//! 3D-BILD IM FENSTER „3D-FRÄSEN“ EINES MODELLS – was die App rechts im Fenster zeigt (show_model, show_side,
//! picked_mesh, simulate in src-ui/c3dh.rs), hier als Dreiecke und Linien für den kleinen Betrachter (meshview.rs):
//! - vor dem Rechnen: das Modell an seiner Stelle auf dem Bett (unten Z 0, Material-Oberkante = Dicke), das Rohteil als
//!   Umriss, darunter die Platte, die vom Material bleibt; von beiden Seiten das Modell mit Stegen im Material;
//!   mit Drehachse das Modell auf der Achse; gewählte Flächen orange, eine Spur vor dem Modell,
//! - danach das Fräsergebnis aus dem G-Code (carvesim.rs, Körper wie carveScene) bzw. rundum auf dem Zylinder.
//! Anders als in der App: die Platte als einfacher Quader; ohne Grafikkarte Farben des Materials statt Material-Bild.
use crate::meshview::{T, V};
use crate::modelcam::{self as mc, MCam};
use crate::view3dwin::{mat_of, Built};
use crate::{carvesim, twoside3d};
use eframe::egui::Color32;
use serde_json::Value;

type Rgb = [f32; 3];

/// höchstens so viele Dreiecke zeigt das Bild (darüber jedes k-te, wie die App)
const SHOW_MAX: f64 = 400_000.0;

/// Farbe des Materials – etwas aufgehellt, damit auch schwarzes Acryl vor dem dunklen Hintergrund zu sehen ist (mat_color)
pub fn mat_color(mat: &str) -> [f64; 3] {
    mat_of(mat).base.map(|c| (c / 255.0) * 0.8 + 0.2)
}
fn rgb(c: [f64; 3]) -> Rgb {
    c.map(|v| v as f32)
}

/// Dreiecke an ihrer Stelle in der Ansicht (unten Z 0, Material-Oberkante = Dicke), 9 Zahlen je Dreieck (view_pos)
pub fn view_pos(m: &MCam, side: Option<&twoside3d::Side>) -> Vec<f64> {
    view_of(m, side, None)
}
/// `show` = andere Dreiecke an derselben Stelle (die kleinen eines Reliefs)
fn view_of(m: &MCam, side: Option<&twoside3d::Side>, show: Option<&[f32]>) -> Vec<f64> {
    if let Some(s) = side {
        let t = m.n("thick");
        let n = m.pos.len() / 9;
        return s.tris.iter().take(n).flatten().flat_map(|p| [p[0], p[1], p[2] + t]).collect();
    }
    let tt = m.n("thick").max(m.n("height"));
    let k = [m.n("sizeX") / m.span[0], m.n("sizeY") / m.span[1], m.n("height") / m.span[2]];
    let (x0, y0) = (m.n("x0"), m.n("y0"));
    let at = |p: [f64; 3]| [(p[0] - m.lo[0]) * k[0] + x0, (p[1] - m.lo[1]) * k[1] + y0, (p[2] - m.hi[2]) * k[2] + tt];
    match show {
        Some(s) => s.chunks_exact(3).flat_map(|p| at([p[0] as f64, p[1] as f64, p[2] as f64])).collect(),
        None => m.pos.chunks_exact(3).flat_map(|p| at([p[0], p[1], p[2]])).collect(),
    }
}

/// 9 Zahlen je Dreieck → Dreiecke (bei sehr vielen nur jedes k-te)
fn tris_of(p: &[f64]) -> Vec<T> {
    let step = 1usize.max(((p.len() as f64) / 9.0 / SHOW_MAX).ceil() as usize);
    p.chunks_exact(9).step_by(step).map(|c| [[c[0], c[1], c[2]], [c[3], c[4], c[5]], [c[6], c[7], c[8]]]).collect()
}

/// Rohteil als Umriss: Quader über der Grundfläche, unten Z 0, oben z1 (stock_box)
fn stock_lines(x0: f64, y0: f64, x1: f64, y1: f64, z1: f64, c: [f64; 3]) -> Vec<(V, V, Color32)> {
    let col = Color32::from_rgb(
        ((c[0] * 0.5 + 0.5) * 255.0) as u8,
        ((c[1] * 0.5 + 0.5) * 255.0) as u8,
        ((c[2] * 0.5 + 0.5) * 255.0) as u8,
    );
    let p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let mut out = vec![];
    for k in 0..4 {
        let (a, b) = (p[k], p[(k + 1) % 4]);
        for z in [0.0, z1] {
            out.push(([a[0], a[1], z], [b[0], b[1], z], col));
        }
        out.push(([a[0], a[1], 0.0], [a[0], a[1], z1], col));
    }
    out
}

/// Quader als Dreiecke (die Platte unter dem Modell)
fn block(x0: f64, y0: f64, x1: f64, y1: f64, z0: f64, z1: f64) -> Vec<T> {
    let c = |i: usize| -> V { [if i & 1 == 0 { x0 } else { x1 }, if i & 2 == 0 { y0 } else { y1 }, if i & 4 == 0 { z0 } else { z1 }] };
    let quads = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    quads.iter().flat_map(|q| [[c(q[0]), c(q[1]), c(q[2])], [c(q[0]), c(q[2]), c(q[3])]]).collect()
}

/// gewählte Flächen farbig, eine Spur vor dem Modell (picked_mesh)
fn picked(m: &MCam, picked: &[u32], view: &[f64]) -> Vec<T> {
    let out = (m.n("sizeX").max(m.n("sizeY")) * 0.0008).max(0.03);
    let mut list = vec![];
    for &t in picked {
        let Some(q) = view.get(t as usize * 9..t as usize * 9 + 9) else { continue };
        let (u, v) = ([q[3] - q[0], q[4] - q[1], q[5] - q[2]], [q[6] - q[0], q[7] - q[1], q[8] - q[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
        let p = |k: usize| [q[k] + n[0] / l * out, q[k + 1] + n[1] / l * out, q[k + 2] + n[2] / l * out];
        list.push([p(0), p(3), p(6)]);
    }
    list
}

/// Bild vor dem Rechnen. rot_tris = Modell auf der Drehachse (nur mit Drehachse), faces = gewählte Dreiecke
pub fn model_scene(m: &MCam, tools: &[Value], mat: &str, faces: &[u32], rot_tris: Option<&[f32]>) -> Built {
    let c = mat_color(mat);
    let mut b = Built::default();
    if let Some(rt) = rot_tris.filter(|_| !m.flat()) {
        let p: Vec<f64> = rt.iter().map(|v| *v as f64).collect();
        b.meshes.push((tris_of(&p), rgb(c)));
        return b;
    }
    let on = m.b("facesOn") && !faces.is_empty();
    if let Some(s) = mc::side(m, tools) {
        let t = m.n("thick");
        let p: Vec<f64> = s.tris.iter().flatten().flat_map(|p| [p[0], p[1], p[2] + t]).collect();
        b.add(tris_of(&p), rgb(c), crate::matlook::look(mat, 0, t, t, 0.0, 0.0));
        b.lines = stock_lines(s.bounds[0], s.bounds[1], s.bounds[2], s.bounds[3], t, c);
        if on {
            b.meshes.push((picked(m, faces, &view_pos(m, Some(&s))), [1.0, 0.55, 0.1]));
        }
        return b;
    }
    let tt = m.n("thick").max(m.n("height"));
    // ein Relief zeigt seine kleinen Dreiecke (das volle Netz hat bis zu 2,4 Millionen) und bringt die Seitenwände mit
    let small = m.relief.as_ref().map(|r| r.preview.as_slice()).filter(|p| !p.is_empty());
    let view = view_of(m, None, small);
    // Material wie die Simulation (c3dh.rs show_model): unter der Oberkante die gefräste Farbe
    b.add(tris_of(&view), rgb(c), crate::matlook::look(mat, 0, tt, tt, 0.0, 0.0));
    let (x0, y0) = (m.n("x0"), m.n("y0"));
    let (x1, y1) = (x0 + m.n("sizeX").max(0.01), y0 + m.n("sizeY").max(0.01));
    b.lines = stock_lines(x0, y0, x1, y1, tt, c);
    // was unter dem Modell vom Material bleibt (Materialdicke − Modellhöhe) als Platte
    let floor = tt - m.n("height");
    if small.is_none() && floor > 0.01 {
        let core = mat_of(mat).core.map(|v| v / 255.0 * 0.78);
        b.meshes.push((block(x0, y0, x1, y1, 0.0, floor), rgb(core)));
    }
    if on {
        let full = if small.is_some() { view_pos(m, None) } else { view };
        b.meshes.push((picked(m, faces, &full), [1.0, 0.55, 0.1]));
    }
    b
}

/// mehrere Seiten: das Modell, wie es am Ende aussieht (Grundfarbe des Materials)
pub fn index_scene(mat: &str, rot_tris: &[f32]) -> Built {
    let c = mat_of(mat).base.map(|v| v / 255.0);
    let p: Vec<f64> = rot_tris.iter().map(|v| *v as f64).collect();
    let mut b = Built::default();
    b.meshes.push((tris_of(&p), rgb(c)));
    b
}

/// Fräser je Abschnitt des G-Codes (simulate in c3dh.rs): Schruppen, Schlichten, Gravieren, Ausschneiden – nur Arbeiten mit Bahnen
pub fn carve_tools(m: &MCam, tools: &[Value], kinds: &[u32]) -> Vec<Option<carvesim::Tool>> {
    let mut out = vec![];
    for (on, id, kind) in [("rough", "roughTool", 0u32), ("finish", "finishTool", 1), ("engrave", "engraveTool", 2), ("cut", "cutTool", 3)] {
        let use_it = match kind {
            2 => mc::engrave_on(m, tools),
            3 => mc::cut_on(m, tools),
            _ => m.b(on),
        };
        let Some(t) = crate::reliefcam::tool(tools, &m.v(id)).filter(|_| use_it && kinds.contains(&kind)) else { continue };
        out.push(serde_json::from_value::<carvesim::Tool>(crate::gcode::js_roundtrip(t.clone())).ok());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scene_of_a_box() {
        let tools = vec![json!({ "id": "a1", "name": "Flat", "type": "endmill", "diameter": 6 }), json!({ "id": "b3", "name": "Ball", "type": "ball", "diameter": 3 })];
        let pos: Vec<f32> = crate::modelcore::tests::cube(0.0, 0.0, 0.0, 30.0, 20.0, 8.0).into_iter().flatten().collect();
        let mut m = mc::defaults(&pos, &tools, None);
        let v = view_pos(&m, None);
        // Oberkante = Dicke 10, unten 2 (Modellhöhe 8)
        let z: Vec<f64> = v.iter().skip(2).step_by(3).copied().collect();
        assert_eq!(z.iter().cloned().fold(f64::NEG_INFINITY, f64::max), 10.0);
        assert_eq!(z.iter().cloned().fold(f64::INFINITY, f64::min), 2.0);
        m.set("facesOn", json!(true));
        let b = model_scene(&m, &tools, "birch", &[0, 1], None);
        // Modell, Platte, gewählte Flächen; 12 Kanten des Rohteils
        assert_eq!(b.meshes.len(), 3);
        assert_eq!(b.meshes[2].0.len(), 2);
        assert_eq!(b.lines.len(), 12);
        // Fräser je Abschnitt nur für Arbeiten mit Bahnen
        let ct = carve_tools(&m, &tools, &[1]);
        assert_eq!(ct.len(), 1);
        assert_eq!(ct[0].as_ref().and_then(|t| t.kind.clone()).as_deref(), Some("ball"));
    }
}
