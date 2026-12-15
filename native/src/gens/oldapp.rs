//! EINMAL ÜBERNEHMEN: Vorlagen der Generator-Fenster (`cnc_craft_gen_presets`) und eigene Teil-Vorlagen
//! (`cnc_craft_own_parts`) der App. Die App merkt sich je Vorlage die Felder des Fensters (Kennung -> Text oder Haken), das
//! Probestück die gespeicherten Werte des Generators – die Tabelle sagt, welches Feld welcher Wert ist. Was nicht passt,
//! bleibt bei der Vorgabe; jeder Generator prüft seine Werte beim Laden selbst (`Generator::load`). Nur gelesen.
use super::{presets, GenWin, Generator};
use serde_json::{json, Map, Value};

/// Merker neben den Werten der Generatoren: schon übernommen
pub const MARK: &str = "nat_gens_taken_over";

/// Art in der App, Generator hier, Anfang der Kennungen, „Feld=Wert“ (ohne „=“: gleicher Name; leer: alle gleich)
const FIELDS: [(&str, &str, &str, &str); 27] = [
    ("vent", "vent", "vt-", "shape w=width h=height r=radius m=margin pat=pattern s=size web sl=slotLength md=mountD mi=mountInset plate"),
    ("box", "boxgen", "box-", "type w d h t f=finger nx ny ov=overhang sh=shelves rad=radius sides tool kerf inner"),
    ("fbx", "shapeBox", "fbx-", "kind pts=points text bold w keep d h t wall bend tool lid f=finger rim kerf"),
    ("sbox", "shadowBox", "sb-", "theme shape h layers frame scene sky text line2 bold tpos=textPos bow cable stand t gap"),
    ("foldbox", "foldBox", "fb-", "style size=outside w=width d=depth h=height t=thickness flap cl=clearance lock win-w=windowW win-h=windowH hang=hangD out=foldOut"),
    ("bird", "birdhouse", "bh-", "kind w d h pitch ov=overhang edge=roofEdge ec=edgeCount tabs=roofTabs hole ent=entrance holeD=hole hanger base bm=baseMargin t f=finger kerf door frame perch drain vent hang"),
    ("ch", "candyHolder", "ch-", "theme shape topper deco build pts=points size t=thickness fill d=diameter w=fillW h=fillH depth clear=clearance count band=bandLen bar barh=barH hang=hanger hd=holeD text line2 bold ts=textSize inner"),
    ("shelf", "shelf", "sh-", "w=width h=height d=depth n=shelves t=thickness b=bottom top o=overhang c=clearance tool rel=relief feet"),
    ("divider", "divider", "dv-", "size=outside w=width d=depth h=height wall t=thickness c=cols cs=colSizes r=rows rs=rowSizes dh=dividerHeight outer cl=clearance gap by k=kerf tool rel=relief"),
    ("hinge", "hinge", "hg-", "pat=pattern panel w=width h=height len=length t=thickness s=spacing c=cut b=bridge a=amplitude sw=slotWidth"),
    ("joint", "joint", "jt-", "kind w=width t=thickness n=count la=lengthA lb=lengthB tool cl=clearance rel=relief ang=angle dep=depth"),
    ("scale", "scale", "sc-", "kind unit len=length w=width hole=holeD r=radius d=diameter num=numerals ch=centerHole th=textH"),
    ("qr", "qrCode", "qr-", "text kind height size ecc"),
    ("puzzle", "puzzle", "pz-", "over clip w h shape cols rows tab jit=jitter"),
    ("mandala", "mandala", "mand-", "d n rings web motif edge center engrave"),
    ("label", "label", "sp-", ""),
    ("keychain", "keychain", "sp-", ""),
    ("frame", "frame", "sp-", ""),
    ("orn", "ornament", "orn-", "theme shape pts=points size text line2 bold vert=vertical ts=textSize inner hang=hanger hd=holeD border deco layers topper scene"),
    ("slot", "slotOrnament", "so-", "theme shape pts=points size t clear hang=hanger hd=holeD deco border"),
    ("fam", "family", "fam-", "layout bar size hd=holeD inner family names bold"),
    ("lt", "letterTopper", "lt-", "text single bold thick=thicken shape edge h w ring mount sw=stickW sl=stickL hd=holeD"),
    ("wt", "wordTiles", "wt-", "words l1=line1 l2=line2 shape d frame foot=footer hole=holeD points mode=separate"),
    ("birth", "birth", "bl-", "letter name date time len=length wt=weight feet ns=nameSize h=height m=margin bold is=infoSize mc=motifCount msz=motifSize"),
    ("name", "nameGen", "ng-", "text bold h=height w=width sp=spacing thick=thicken score con=connect bar out=outline inner hang=hanger hd=holeD"),
    // „Z-Nullpunkt geprüft“ (zConfirmed) kommt nie aus einer Vorlage der App: das bestätigt man vor jedem Fokus-Test selbst
    ("tc", "testCard", "tc-", ""),
    ("mt", "materialTest", "mt-", "mode rowvar=rowVar cols pmin=pMin pmax=pMax rows rmin=rMin rmax=rMax speed interval passes cell gap texth=textH lpower=labelPower lspeed=labelSpeed labels"),
];
const NEVER: [&str; 1] = ["zConfirmed"];

/// Feld der App als Wert derselben Art wie die Vorgabe
fn typed(base: Option<&Value>, v: &Value) -> Option<Value> {
    Some(match (base, v) {
        (Some(Value::Bool(_)), Value::Bool(b)) => json!(b),
        // Auswahl statt Haken: „innen/außen“, „graviert/getrennt“
        (Some(Value::Bool(_)), Value::String(s)) if matches!(s.as_str(), "in" | "out" | "sep" | "eng") => json!(s == "out" || s == "sep"),
        (Some(Value::Number(_)), Value::String(s)) => json!(s.trim().parse::<f64>().ok().filter(|x| x.is_finite())?),
        (Some(Value::String(_)) | None, Value::String(s)) => json!(s),
        (None, Value::Bool(b)) => json!(b),
        _ => return None,
    })
}

fn fresh(key: &str) -> Option<Box<dyn Generator>> {
    super::all().into_iter().find(|g| g.key() == key)
}

/// Vorlage der App -> (Generator, gespeicherte Werte); None = unbekannte Art oder kein Feld passt
fn convert(kind: &str, values: &Map<String, Value>) -> Option<(&'static str, String)> {
    let (_, key, pre, fields) = FIELDS.iter().find(|f| f.0 == kind)?;
    let mut g = fresh(key)?;
    let mut all: Map<String, Value> = serde_json::from_str(&g.save()).ok()?;
    let mut hit = 0;
    // Vogelhaus: je Art (Nistkasten, Anhänger) eigene Werte
    let sub = (kind == "bird").then(|| if values.get("bh-kind").and_then(Value::as_str) == Some("ornament") { "ornament" } else { "nest" });
    if let Some(s) = sub {
        all.insert("kind".into(), json!(s));
    }
    let base = match sub {
        Some(s) => all.get_mut(s)?.as_object_mut()?,
        None => &mut all,
    };
    for (id, v) in values {
        let Some(id) = id.strip_prefix(pre) else { continue };
        // Einflugloch: Auswahl beim Nistkasten, Zahl beim Anhänger – das andere Feld ist im Fenster ausgeblendet
        if sub == Some("nest") && id == "holeD" || sub == Some("ornament") && id == "hole" {
            continue;
        }
        let name = if fields.is_empty() {
            base.contains_key(id).then_some(id)
        } else {
            fields.split(' ').find_map(|f| f.split_once('=').map_or((f == id).then_some(f), |(a, b)| (a == id).then_some(b)))
        };
        let Some(name) = name.filter(|n| !NEVER.contains(n)) else { continue };
        if let Some(v) = typed(base.get(name), v) {
            base.insert(name.to_string(), v);
            hit += 1;
        }
    }
    if hit == 0 {
        return None;
    }
    g.load(&Value::Object(all).to_string());
    Some((g.key(), g.save()))
}

impl GenWin {
    /// Vorlagen und eigene Teile der App dazu (was hier schon so heißt, bleibt). Gibt die Anzahl
    pub fn take_over(&mut self, old_presets: Option<&str>, old_parts: Option<&str>) -> usize {
        let parse = |t: Option<&str>| t.and_then(|t| serde_json::from_str::<Value>(t).ok()).unwrap_or(Value::Null);
        let mut n = 0;
        let olds = parse(old_presets);
        for (kind, list) in olds.as_object().into_iter().flatten() {
            for p in list.as_array().into_iter().flatten().take(60) {
                let (Some(name), Some(vals)) = (p["name"].as_str(), p["values"].as_object()) else { continue };
                let Some((key, text)) = convert(kind, vals) else { continue };
                let has = self.presets.list(key).iter().any(|(m, _)| m.to_lowercase() == name.trim().to_lowercase());
                n += usize::from(!has && self.presets.add(key, name, text).is_some());
            }
        }
        if n > 0 {
            self.stored.retain(|(k, _)| *k != presets::STORE_KEY);
            self.stored.push((presets::STORE_KEY, self.presets.to_text()));
        }
        let parts = parse(old_parts);
        if let Some(g) = self.gens.iter_mut().find(|g| g.key() == "own") {
            let count = |g: &dyn Generator| parse(Some(&g.save()))["owns"].as_array().map_or(0, Vec::len);
            let (mut v, was) = (parse(Some(&g.save())), count(g.as_ref()));
            if let Some(owns) = v["owns"].as_array_mut() {
                for p in parts.as_array().into_iter().flatten().take(200) {
                    let (Some(name), Some(src)) = (p["name"].as_str(), p["src"].as_str()) else { continue };
                    if !owns.iter().any(|o| o["name"].as_str() == Some(name.trim())) {
                        owns.push(json!({ "name": name, "src": src }));
                    }
                }
                if owns.len() > was {
                    // load prüft Namen, Länge und Anzahl
                    g.load(&v.to_string());
                    self.stored.retain(|(k, _)| *k != g.store_key());
                    self.stored.push((g.store_key(), g.save()));
                    n += count(g.as_ref()).saturating_sub(was);
                }
            }
        }
        self.stored.push((MARK, "1".into()));
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jeder Wert der Tabelle gehört zum Generator: er steht in dessen gespeicherten Werten
    #[test]
    fn every_field_exists() {
        // stehen nur dort, wenn sie gesetzt sind
        const OPTIONAL: [(&str, &str); 4] = [("fbx", "text"), ("fbx", "bold"), ("fbx", "wall"), ("fam", "family")];
        for (kind, key, _, fields) in FIELDS {
            let mut all: Value = serde_json::from_str(&fresh(key).unwrap_or_else(|| panic!("{key}")).save()).unwrap();
            if kind == "bird" {
                all = all["nest"].take();
            }
            for f in fields.split(' ').filter(|f| !f.is_empty()) {
                let name = f.split_once('=').map_or(f, |x| x.1);
                assert!(all.get(name).is_some() || OPTIONAL.contains(&(kind, name)), "{kind}: {name}");
            }
        }
    }

    #[test]
    fn presets_and_own_parts_come_along_once() {
        let mut g = GenWin::new(|_| None);
        let old = json!({
            "hinge": [{ "name": "Lamp", "values": { "hg-pat": "wave", "hg-panel": false, "hg-w": "321.5", "hg-h": "nonsense", "hg-x": "1" } }],
            "foldbox": [{ "name": "Out", "values": { "fb-size": "out", "fb-w": "77", "fb-lock": true } }, { "name": "", "values": { "fb-w": "1" } }],
            "bird": [{ "name": "Small", "values": { "bh-kind": "ornament", "bh-w": "66", "bh-hole": "32", "bh-holeD": "14" } }],
            "keychain": [{ "name": "Tag", "values": { "sp-text": "Hi" } }],
            "tc": [{ "name": "Card", "values": { "tc-cardW": "123", "tc-zConfirmed": true } }],
            "elsewhere": [{ "name": "x", "values": { "a-b": "1" } }],
            "vent": "broken"
        });
        let parts = json!([{ "name": "Mine", "src": "title \"\"\noutside rect 0, 0, 10, 10, 0\n" }, { "name": "" , "src": "x" }, { "name": "Big", "src": "x".repeat(2_000_000) }]);
        assert_eq!(g.take_over(Some(&old.to_string()), Some(&parts.to_string())), 6);
        let val = |g: &GenWin, k: &str| serde_json::from_str::<Value>(&g.presets.list(k)[0].1).unwrap();
        let h = val(&g, "hinge");
        assert_eq!((h["pattern"].as_str(), h["panel"].as_bool(), h["width"].as_f64()), (Some("wave"), Some(false), Some(321.5)));
        // keine Zahl: Vorgabe
        let d: Value = serde_json::from_str(&fresh("hinge").unwrap().save()).unwrap();
        assert_eq!(h["height"], d["height"]);
        let f = val(&g, "foldBox");
        assert_eq!((f["outside"].as_bool(), f["width"].as_f64(), f["lock"].as_bool()), (Some(true), Some(77.0), Some(true)));
        let b = val(&g, "birdhouse");
        assert_eq!((b["kind"].as_str(), b["ornament"]["w"].as_f64(), b["ornament"]["hole"].as_f64()), (Some("ornament"), Some(66.0), Some(14.0)));
        assert_eq!(val(&g, "keychain")["text"], "Hi");
        let t = val(&g, "testCard");
        assert_eq!((t["cardW"].as_f64(), t["zConfirmed"].as_bool()), (Some(123.0), Some(false)));
        // beim nächsten Start: gespeichert, nichts doppelt
        let saved = g.stored.clone();
        let mut again = GenWin::new(|k| saved.iter().rev().find(|(n, _)| *n == k).map(|(_, v)| v.clone()));
        assert_eq!(again.take_over(Some(&old.to_string()), Some(&parts.to_string())), 0);
        assert!(saved.iter().any(|(k, _)| *k == MARK));
        // kaputte Daten: nichts passiert
        assert_eq!(GenWin::new(|_| None).take_over(Some("{"), Some("[1,2]")), 0);
    }
}
