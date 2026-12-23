//! SCHRITTE NACH DEM G-CODE in einem Aufruf: Bogen-Glättung (arcfit.rs), Sperrzonen (keepout.rs), Drehachse
//! (rotarywrap.rs), eigene Zeilen (gcodelines.rs), danach „passt es ins Rohteil?“ (inputs.rs). Ein Schritt ohne Angaben fällt weg; der Text geht nur
//! einmal hin und zurück. Die Sätze dazu macht das Fenster (src/cam.ts), hier stehen nur Zahlen.

use crate::{arcfit, curved, gcodelines, inputs, keepout, rotarywrap, spindlestart};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Arc {
    tol: f64,
}
#[derive(Deserialize)]
pub struct Keep {
    zones: Vec<keepout::Zone>,
    radius: f64,
    note: String,
}
#[derive(Deserialize)]
pub struct Rotary {
    options: rotarywrap::Options,
    /// Kommentarzeilen über dem umgerechneten Programm
    head: Vec<String>,
}
#[derive(Deserialize)]
pub struct Fit {
    boxes: Vec<inputs::Box4>,
    stock: inputs::StockRect,
}
#[derive(Deserialize)]
pub struct Steps {
    arc: Option<Arc>,
    keep: Option<Keep>,
    rotary: Option<Rotary>,
    fit: Option<Fit>,
    /// eigene G-Code-Zeilen (Anfang, zwischen, Ende)
    #[serde(default)]
    own: Option<gcodelines::Own>,
    /// Fräse: Umrichter über M8 und Wartezeit nach dem Spindelstart (spindlestart.rs)
    #[serde(default)]
    spindle: Option<spindlestart::Step>,
    /// Laser auf einem gewölbten Teil: Z folgt der Oberfläche (curved.rs)
    #[serde(default)]
    surface: Option<curved::Step>,
}

/// { gcode (null = die Drehachse geht nicht), arc, keep, rotary (umgerechnet), rotaryError, fit, surface, surfaceError } – nur für die Schritte, die es gab
pub fn finish(gcode: String, s: &Steps) -> Value {
    let mut g = gcode;
    let mut out = json!({});
    if let Some(a) = &s.arc {
        let r = arcfit::fit_arcs(&g, a.tol);
        out["arc"] = json!({ "before": r.before, "after": r.after, "arcs": r.arcs });
        g = r.gcode;
    }
    if let Some(k) = &s.keep {
        let r = keepout::apply_keep_outs(&g, &k.zones, k.radius, &k.note);
        out["keep"] = json!({ "raised": r.raised, "unsure": r.unsure, "hits": r.hits });
        g = r.gcode;
    }
    if let Some(o) = &s.rotary {
        let lines: Vec<String> = g.split('\n').map(String::from).collect();
        match rotarywrap::wrap_gcode(&lines, &o.options) {
            Ok(l) => {
                g = o.head.iter().chain(&l).map(String::as_str).collect::<Vec<_>>().join("\n");
                out["rotary"] = json!(true);
            }
            Err((error, line)) => {
                out["rotaryError"] = json!({ "error": error, "line": line });
                out["gcode"] = Value::Null;
                return out;
            }
        }
    }
    if let Some(f) = &s.fit {
        out["fit"] = json!({ "outside": inputs::count_outside(&f.boxes, f.stock, 0.05), "deepest": inputs::deepest_z(&g) });
    }
    // vor den eigenen Zeilen: was dort steht, bleibt wie geschrieben
    if let Some(sp) = &s.spindle {
        g = sp.run(&g);
    }
    if let Some(sf) = &s.surface {
        let lines: Vec<String> = g.split('\n').map(String::from).collect();
        match curved::follow(&lines, sf) {
            Ok(r) => {
                out["surface"] = json!({ "min": r.min, "max": r.max, "steep": r.steep });
                g = r.lines.join("\n");
            }
            Err(e) => {
                out["surfaceError"] = json!(e);
                out["gcode"] = Value::Null;
                return out;
            }
        }
    }
    // erst hier: eigene Fahrten sollen bei „passt es ins Rohteil?“ nicht mitzählen
    if let Some(o) = &s.own {
        g = gcodelines::insert(&g, o);
    }
    out["gcode"] = json!(g);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(v: Value) -> Steps {
        serde_json::from_value(v).unwrap()
    }
    const G: &str = "G21\nG90\nG0 Z5\nG0 X0 Y0\nG0 X50 Y0 Z2\nG1 Z-3 F100\nG1 X60 Y5";

    #[test]
    fn no_step_leaves_the_text_alone() {
        assert_eq!(finish(G.into(), &steps(json!({}))), json!({ "gcode": G }));
        assert_eq!(finish(G.into(), &steps(json!({ "arc": null, "keep": null, "rotary": null, "fit": null }))), json!({ "gcode": G }));
        // Spindel-Schritt mit Standard-Einstellung: derselbe Text
        assert_eq!(finish(G.into(), &steps(json!({ "spindle": { "raw": r#"{"m8":false,"wait":2}"#, "on": "x", "off": "y", "spinUp": "z" } }))), json!({ "gcode": G }));
    }

    /// Gewölbtes Teil: Z folgt, eigene Zeilen bleiben wie geschrieben; geht es nicht, gibt es keinen G-Code
    #[test]
    fn the_curved_part_comes_before_your_own_lines() {
        let st = |dia: f64| steps(json!({ "surface": { "surface": { "kind": "cyl", "dia": dia, "alongX": true, "c": 0 }, "gap": 0, "half": 0, "head": ["(h)"] },
            "own": { "start": ["G0 Y500"], "between": [], "end": [] } }));
        let g = "G21\nG90\nM4 S0\nG0 X0 Y30\nG1 X10 S50 F900\nM5\nM30";
        let r = finish(g.into(), &st(100.0));
        let t = r["gcode"].as_str().unwrap_or("");
        assert!(t.contains("(h)\n") && t.contains("G0 Y500") && t.contains("G1 X10 Y30 Z-10 S50 F900"), "{t}");
        assert_eq!(r["surface"]["min"], json!(-10.0));
        let r = finish(g.into(), &st(40.0));
        assert_eq!((&r["gcode"], &r["surfaceError"]["error"], &r["surfaceError"]["line"]), (&Value::Null, &json!("curve.errOff"), &json!(4)));
    }

    /// Der Reihe nach dasselbe wie jeder Schritt einzeln
    #[test]
    fn same_as_the_steps_one_by_one() {
        let zone = json!([{ "pts": [{ "x": 20, "y": -5 }, { "x": 30, "y": -5 }, { "x": 30, "y": 5 }, { "x": 20, "y": 5 }], "height": 15, "margin": 5 }]);
        let opts = json!({ "axis": "a", "driveDia": 40, "partDia": 40, "mmPerRot": 100, "depthFeed": true });
        let all = finish(
            G.into(),
            &steps(json!({ "arc": { "tol": 0.01 }, "keep": { "zones": zone, "radius": 1.5, "note": "(k)" }, "rotary": { "options": opts, "head": ["(h)"] },
                "fit": { "boxes": [{ "x0": 0, "y0": 0, "x1": 90, "y1": 5 }], "stock": { "x": 0, "y": 0, "w": 80, "h": 80 } } })),
        );
        let a = arcfit::fit_arcs(G, 0.01);
        let zones: Vec<keepout::Zone> = serde_json::from_value(zone).unwrap();
        let k = keepout::apply_keep_outs(&a.gcode, &zones, 1.5, "(k)");
        let lines: Vec<String> = k.gcode.split('\n').map(String::from).collect();
        let w = rotarywrap::wrap_gcode(&lines, &serde_json::from_value(opts).unwrap()).unwrap();
        assert!(k.raised > 0);
        assert_eq!(all["gcode"], json!(format!("(h)\n{}", w.join("\n"))));
        assert_eq!(all["arc"]["before"], json!(a.before));
        assert_eq!(all["keep"]["raised"], json!(k.raised));
        assert_eq!(all["rotary"], json!(true));
        assert_eq!(all["fit"], json!({ "outside": 1, "deepest": -3.0 }));
    }

    #[test]
    fn own_lines_come_last() {
        let s = steps(json!({ "own": { "start": ["M7"], "end": ["M9"], "notes": ["(own)", "(end)"] } }));
        assert_eq!(finish(G.into(), &s)["gcode"], json!("G21\nG90\n(own)\nM7\n(end)\nG0 Z5\nG0 X0 Y0\nG0 X50 Y0 Z2\nG1 Z-3 F100\nG1 X60 Y5\n(own)\nM9\n(end)"));
    }

    #[test]
    fn rotary_refusal_gives_no_program() {
        let o = json!({ "rotary": { "options": { "axis": "a", "driveDia": 40, "partDia": 40, "mmPerRot": 100, "depthFeed": true }, "head": [] }, "fit": null });
        assert_eq!(finish("G91\nG1 X1 Y1 F100".into(), &steps(o)), json!({ "gcode": null, "rotaryError": { "error": "relative", "line": 2 } }));
    }
}
