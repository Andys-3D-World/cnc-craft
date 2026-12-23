//! MASCHINE UND WERKZEUG IN DER MATERIAL-ANSICHT DER SIMULATION – wie MaterialRendererRust in src/sim/simCarveGlRust.ts
//! und render() in src-ui/simmat.rs der App:
//! - Bett mit Nuten, Spannpratzen aus den Sperrzonen, Portal und Schlitten: `machine_part` aus core/src/machmesh.rs
//!   (hier unverändert eingebunden, mit seinem Zwillings-Test gegen die Fixture der App),
//! - Fräser mit Schaft, Spannmutter und Spindel aus `toolmesh.rs` (Umriss der Schneide wie toolMesh in
//!   simCarveGlRust.ts: 15 Punkte, Höhe aus simcarve.rs `tool_height`), Laserkopf bzw. Brenner mit Strahl/Lichtbogen,
//! - Reihenfolge wie die App: Bett und fester Teil des Werkzeugs zuerst, dann durchscheinend Strahl, Rest des Werkzeugs,
//!   Pratzen, Schlitten, Portal. Nur Anzeige – nichts geht an die Maschine.
use crate::mesh3d::{GpuMesh, Style, Vtx};
use crate::{machmesh, simcarve, toolmesh};
use serde_json::{json, Value};
use std::sync::Arc;

/// Abstand Düse – Werkstück beim Laser (mm), wie LASER_FOCUS in simmat.rs
const LASER_FOCUS: f32 = 6.0;

/// Netz aus Zahlen wie machine_part (10 je Ecke: Lage, Normale, Farbe, Deckkraft) mit Teilen (Anzahl Zahlen je Teil)
fn gpu(key: u64, data: &[f32], parts: &[usize]) -> Arc<GpuMesh> {
    let mut verts = Vec::with_capacity(data.len() / 10);
    for v in data.chunks_exact(10) {
        verts.push(Vtx { p: [v[0], v[1], v[2]], n: [v[3], v[4], v[5]], c: [v[6], v[7], v[8]], uv: [v[9], 0.0] });
    }
    let mut out = Vec::with_capacity(parts.len());
    let mut at = 0u32;
    for &n in parts {
        let c = (n / 10) as u32;
        out.push((at, c));
        at += c;
    }
    Arc::new(GpuMesh { key, verts, parts: out, map: None })
}

fn hash(s: &str, salt: u64) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ salt;
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn f32s(v: Vec<f64>) -> Vec<f32> {
    v.into_iter().map(|x| x as f32).collect()
}

/// Fräser-Netz (toolMesh in simCarveGlRust.ts): fester und durchscheinender Teil, Höhe bis zur Spindel
pub fn mill_tool(tool: Option<&Value>) -> (Vec<f32>, Vec<f32>, f64) {
    let geom: Option<simcarve::ToolGeom> = tool.and_then(|t| serde_json::from_value(t.clone()).ok());
    let tl: Option<toolmesh::Tool> = tool.and_then(|t| serde_json::from_value(t.clone()).ok());
    let h = simcarve::holder_for(geom.as_ref());
    // T-Nut-Fräser: dünner Hals über dem Kopf, der Schaft fängt am Hals an
    let slot = tool.and_then(crate::tslot::Bit::of);
    let hd = toolmesh::Holder {
        r: slot.map_or(h.r, |b| b.neck / 2.0),
        shank_r: h.shank_r,
        flute_len: h.flute_len.min(h.stickout),
        stickout: h.stickout,
        holder_r: h.holder_r,
        holder_h: tool.and_then(|t| t.get("holderH")).and_then(Value::as_f64).filter(|v| *v > 0.0).unwrap_or(18.0),
        spindle_r: 26f64.max(h.holder_r + 6.0),
        spindle_h: 70.0,
    };
    let mut outline: Vec<[f64; 2]> = (0..15)
        .map(|k| {
            let r = k as f64 / 14.0 * h.r;
            let z = simcarve::tool_height(geom.as_ref(), r);
            [r, (if z.is_finite() { z } else { 0.0 }).min(h.flute_len)]
        })
        .collect();
    outline.push([h.r, h.flute_len]);
    if let Some(b) = slot {
        let (r, n) = (b.head / 2.0, b.neck / 2.0);
        outline = vec![[0.0, 0.0], [r, 0.0], [r, b.h], [n, b.h], [n, h.flute_len.max(b.h + 0.1)]];
    }
    let (solid, ghost) = toolmesh::mill_tool_mesh(tl.as_ref(), &hd, &outline);
    (solid, ghost, hd.stickout + hd.holder_h)
}

/// Netze der Maschine und des Werkzeugs (einmal gebaut, je Bild nur verschoben)
#[derive(Default)]
pub struct Rig {
    tool_key: String,
    /// Werkzeug: fester Teil, durchscheinender Teil
    tool: Option<Arc<GpuMesh>>,
    /// Strahl / Lichtbogen (z = 0…1)
    beam: Option<Arc<GpuMesh>>,
    head: f64,
    env_key: String,
    /// Bett, Pratzen
    env: Option<Arc<GpuMesh>>,
    /// Schlitten, Portal
    moving: Option<Arc<GpuMesh>>,
}

/// Lage des Werkzeugs in einem Bild
pub struct At {
    pub tool: [f32; 3],
    /// Strahl an (Schnitt)
    pub on: bool,
    /// Drehung des Fräsers (rad)
    pub spin: f32,
}

impl Rig {
    /// Werkzeug der Stelle: Fräser (Bibliothek/Kommentar) bzw. Laserkopf / Brenner
    pub fn set_tool(&mut self, kind: &str, tool: Option<&Value>) {
        let key = format!("{kind}|{}", if kind == "mill" { tool.map(Value::to_string).unwrap_or_default() } else { String::new() });
        if key == self.tool_key {
            return;
        }
        self.tool_key = key.clone();
        let (solid, ghost, beam, head) = if kind == "mill" {
            let (s, g, h) = mill_tool(tool);
            (s, g, vec![], h)
        } else {
            let k = if kind == "plasma" { machmesh::Kind::Plasma } else { machmesh::Kind::Laser };
            let (s, g) = machmesh::head(k);
            (f32s(s), f32s(g), f32s(machmesh::beam(k)), if kind == "plasma" { 60.0 } else { 40.0 })
        };
        let mut all = solid.clone();
        all.extend_from_slice(&ghost);
        self.tool = Some(gpu(hash(&key, 1), &all, &[solid.len(), ghost.len()]));
        self.beam = (!beam.is_empty()).then(|| gpu(hash(&key, 2), &beam, &[beam.len()]));
        self.head = head;
    }

    /// Bett, Pratzen, Portal, Schlitten (wie env in simCarveGlRust.ts); zones = Sperrzonen {pts, height}
    pub fn set_env(&mut self, kind: &str, bed: [f64; 2], t: f64, zones: &[Value]) {
        let spec = json!({ "kind": kind, "w": bed[0], "h": bed[1], "t": t, "head": self.head.round(), "zones": zones }).to_string();
        if spec == self.env_key {
            return;
        }
        let part = |name: &str| f32s(machmesh::part(name, &spec));
        let (bed_m, clamps) = (part("bed"), part("clamps"));
        let mut a = bed_m.clone();
        a.extend_from_slice(&clamps);
        self.env = Some(gpu(hash(&spec, 3), &a, &[bed_m.len(), clamps.len()]));
        let (car, gan) = (part("carriage"), part("gantry"));
        let mut b = car.clone();
        b.extend_from_slice(&gan);
        self.moving = Some(gpu(hash(&spec, 4), &b, &[car.len(), gan.len()]));
        self.env_key = spec;
    }

    /// Netze und Aussehen für mesh3d::paint_many (nach dem Material). `env` = Maschine zeigen, `at` = Werkzeug (None = keins)
    pub fn items(&self, env: bool, at: Option<&At>, laser: bool) -> Vec<(Arc<GpuMesh>, Vec<Style>)> {
        let fixed = |o: [f32; 3], ghost: bool| Style::Machine { at: o, spin: 0.0, zmap: [0.0, 1.0], ghost };
        let mut out = Vec::new();
        if let Some(a) = at {
            let [tx, ty, tz] = a.tool;
            if let (true, Some(b)) = (a.on, &self.beam) {
                let zs = -tz.max(0.0);
                let ze = if laser { LASER_FOCUS } else { 0.0 };
                if ze - zs > 0.05 {
                    out.push((b.clone(), vec![Style::Machine { at: a.tool, spin: 0.0, zmap: [zs, ze - zs], ghost: true }]));
                }
            }
            if let Some(t) = &self.tool {
                out.push((t.clone(), vec![Style::Machine { at: a.tool, spin: a.spin, zmap: [0.0, 1.0], ghost: false }, fixed(a.tool, true)]));
            }
            if env {
                if let Some(e) = &self.env {
                    out.push((e.clone(), vec![fixed([0.0; 3], false), fixed([0.0; 3], true)]));
                }
                if let Some(m) = &self.moving {
                    out.push((m.clone(), vec![fixed([tx, ty, tz.max(0.0)], true), fixed([0.0, ty, 0.0], true)]));
                }
            }
        } else if env {
            if let Some(e) = &self.env {
                out.push((e.clone(), vec![fixed([0.0; 3], false), fixed([0.0; 3], true)]));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mill_tool_and_machine_parts() {
        let t = json!({ "type": "endmill", "diameter": 6, "fluteLen": 15 });
        let (s, g, head) = mill_tool(Some(&t));
        assert!(s.len() > 1000 && s.len() % 10 == 0 && g.len() % 10 == 0);
        // Spitze des Fräsers bei z = 0, Spindel darüber
        let zmin = s.chunks_exact(10).map(|v| v[2]).fold(f32::INFINITY, f32::min);
        assert!(zmin.abs() < 1e-3, "{zmin}");
        assert!(head > 30.0);
        let mut r = Rig::default();
        r.set_tool("mill", Some(&t));
        r.set_env("mill", [300.0, 300.0], 3.0, &[json!({ "pts": [{ "x": 10, "y": 10 }, { "x": 30, "y": 10 }, { "x": 30, "y": 30 }], "height": 10, "margin": 2 })]);
        let a = At { tool: [10.0, 20.0, 5.0], on: true, spin: 0.3 };
        let items = r.items(true, Some(&a), false);
        // Fräser (kein Strahl), Bett+Pratzen, Schlitten+Portal
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|(m, st)| m.parts.len() == st.len()));
        let bed = &items[1].0;
        assert!(bed.parts[0].1 > 0 && bed.parts[1].1 > 0);
        // Laser: Strahl nur beim Schneiden
        r.set_tool("laser", None);
        assert_eq!(r.items(false, Some(&a), true).len(), 2);
        let off = At { on: false, ..a };
        assert_eq!(r.items(false, Some(&off), true).len(), 1);
    }
}
