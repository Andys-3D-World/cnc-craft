//! MATERIALIEN DER ANZEIGE – Farben und Aussehen je Material (früher die Tabelle in src/materialView.ts; dort steht, was
//! die Felder bedeuten). Nur Anzeige: am G-Code ändert sich nichts.

use serde_json::{json, Value};

type Rgb = [u8; 3];
/// blankes Alu unter der Eloxalschicht
const ALU: Rgb = [214, 218, 224];

struct Mat {
    id: &'static str,
    group: &'static str,
    kind: &'static str,
    base: Rgb,
    burn: Rgb,
    core: Option<Rgb>,
    layers: Option<Rgb>,
    gloss: Option<f64>,
}
const fn m(id: &'static str, group: &'static str, kind: &'static str, base: Rgb, burn: Rgb) -> Mat {
    Mat {
        id,
        group,
        kind,
        base,
        burn,
        core: None,
        layers: None,
        gloss: None,
    }
}

#[rustfmt::skip]
const MATERIALS: &[Mat] = &[
    // Holz
    m("birch", "wood", "wood", [232, 211, 176], [64, 38, 22]),
    m("beech", "wood", "wood", [222, 184, 142], [66, 38, 20]),
    m("oak", "wood", "wood", [196, 160, 112], [58, 36, 20]),
    m("walnut", "wood", "wood", [128, 84, 54], [36, 20, 11]),
    Mat { layers: Some([176, 146, 98]), ..m("plywood", "wood", "plywood", [228, 206, 166], [62, 38, 22]) },
    Mat { core: Some([158, 116, 78]), ..m("mdf", "wood", "mdf", [176, 134, 92], [42, 26, 15]) },
    m("cork", "wood", "cork", [186, 142, 98], [52, 32, 18]),
    // Kunststoff
    Mat { gloss: Some(0.85), ..m("acrylBlack", "plastic", "acrylic", [20, 20, 23], [226, 226, 230]) },
    Mat { gloss: Some(0.8), ..m("acrylWhite", "plastic", "acrylic", [238, 238, 234], [206, 206, 202]) },
    Mat { gloss: Some(0.9), ..m("acrylClear", "plastic", "acrylic", [196, 222, 234], [246, 250, 252]) },
    Mat { gloss: Some(0.85), ..m("acrylRed", "plastic", "acrylic", [190, 30, 38], [238, 168, 168]) },
    Mat { core: Some([240, 240, 238]), gloss: Some(0.45), ..m("laminate", "plastic", "laminate", [26, 26, 28], [240, 240, 238]) },
    Mat { gloss: Some(0.4), ..m("pom", "plastic", "plastic", [236, 234, 226], [196, 176, 146]) },
    Mat { gloss: Some(0.25), ..m("hdpe", "plastic", "plastic", [242, 242, 238], [208, 202, 186]) },
    m("pvcFoam", "plastic", "foam", [245, 245, 243], [150, 128, 96]),
    m("xpsFoam", "plastic", "foam", [150, 198, 128], [96, 120, 70]),
    // Metall
    Mat { core: Some(ALU), gloss: Some(0.7), ..m("aluRaw", "metal", "brushed", [198, 202, 208], [120, 122, 126]) },
    Mat { core: Some(ALU), gloss: Some(0.3), ..m("aluE6EV1", "metal", "anodized", [184, 188, 192], [238, 240, 242]) },
    Mat { core: Some(ALU), gloss: Some(0.3), ..m("aluE6C4", "metal", "anodized", [114, 86, 58], [230, 228, 222]) },
    Mat { core: Some(ALU), gloss: Some(0.3), ..m("anodized", "metal", "anodized", [32, 34, 38], [218, 218, 218]) },
    Mat { core: Some([216, 182, 98]), gloss: Some(0.75), ..m("brass", "metal", "brushed", [200, 166, 82], [92, 72, 40]) },
    Mat { core: Some([216, 136, 92]), gloss: Some(0.75), ..m("copper", "metal", "brushed", [192, 114, 74], [82, 42, 26]) },
    Mat { core: Some([178, 182, 188]), gloss: Some(0.45), ..m("steel", "metal", "metal", [128, 132, 138], [62, 62, 66]) },
    Mat { core: Some([198, 202, 208]), gloss: Some(0.75), ..m("stainless", "metal", "brushed", [178, 182, 188], [42, 38, 42]) },
    // Sonstiges
    Mat { core: Some([196, 188, 120]), gloss: Some(0.55), ..m("pcb", "other", "pcb", [186, 118, 74], [44, 32, 22]) },
    m("leather", "other", "leather", [166, 110, 70], [56, 32, 18]),
    m("slate", "other", "slate", [58, 63, 68], [205, 205, 205]),
    Mat { gloss: Some(0.35), ..m("granite", "other", "stone", [86, 86, 90], [222, 222, 222]) },
    m("cardboard", "other", "card", [201, 168, 121], [72, 46, 26]),
];

/// Alle Materialien in der Reihenfolge der Auswahl-Liste; was ein Material nicht hat, fehlt
pub fn table() -> Value {
    let all = MATERIALS.iter().map(|x| {
        let mut v =
            json!({ "id": x.id, "group": x.group, "kind": x.kind, "base": x.base, "burn": x.burn });
        if let Some(c) = x.core {
            v["core"] = json!(c);
        }
        if let Some(l) = x.layers {
            v["layers"] = json!(l);
        }
        if let Some(g) = x.gloss {
            v["gloss"] = json!(g);
        }
        v
    });
    Value::Array(all.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_complete_and_names_only_what_a_material_has() {
        let t = table();
        let list = t.as_array().unwrap();
        assert_eq!(list.len(), 29);
        assert_eq!(
            list[0],
            json!({ "id": "birch", "group": "wood", "kind": "wood", "base": [232, 211, 176], "burn": [64, 38, 22] })
        );
        let mut ids: Vec<&str> = MATERIALS.iter().map(|m| m.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), list.len());
    }
}
