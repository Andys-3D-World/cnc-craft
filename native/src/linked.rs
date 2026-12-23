//! VERKNÜPFTE KOPIEN IM PROBESTÜCK – wie src-ui/linkedw.rs (Verdrahtung) und src/editor/linkRust.ts (Platzhalter).
//! Die Rechnung ist die der App (core/src/linkedcopies.rs, unverändert eingebunden): Abgleich nach jedem
//! Rückgängig-Schritt (Editor::record), Auffrischen nach Rückgängig/Wiederholen, die Befehle (verknüpft duplizieren,
//! Original wählen, Familie wählen, lösen), die Sperre fürs Punkte-Werkzeug und die Markierung auf der Zeichenfläche
//! (Ketten-Abzeichen, gestrichelter Umriss der Familie).
//!
//! Lange Texte (Bilddaten …) gehen wie in der App nur als Platzhalter in die Rechnung (`Holder`): so ist der Stempel
//! eines Originals (link.h) derselbe wie in der App, und eine Datei aus der App wird nicht unnötig neu gebaut.
use crate::editcmd::{Msg, Sel};
use crate::linkedcopies as lc;
use crate::project::Project;
use crate::shapes;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

/// ab dieser Länge (UTF-16) geht ein Text nur als Platzhalter in die Rechnung (LONG in linkRust.ts)
const LONG: usize = 512;
const MARK: &str = "\u{0}cnc:";

/// 53-Bit-Prüfsumme eines Textes (cyrb53, sum53 in linkRust.ts) als Zahl zur Basis 36
pub fn sum53(s: &str) -> String {
    let (mut h1, mut h2): (u32, u32) = (0xdead_beef, 0x41c6_ce57);
    for c in s.encode_utf16() {
        h1 = (h1 ^ c as u32).wrapping_mul(2_654_435_761);
        h2 = (h2 ^ c as u32).wrapping_mul(1_597_334_677);
    }
    h1 = (h1 ^ (h1 >> 16)).wrapping_mul(2_246_822_507) ^ (h2 ^ (h2 >> 13)).wrapping_mul(3_266_489_909);
    h2 = (h2 ^ (h2 >> 16)).wrapping_mul(2_246_822_507) ^ (h1 ^ (h1 >> 13)).wrapping_mul(3_266_489_909);
    let mut v = 4_294_967_296u64 * (2_097_151 & h2) as u64 + h1 as u64;
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(D[(v % 36) as usize]);
        v /= 36;
        if v == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// Platzhalter für einen Auftrag (Holder in linkRust.ts): hin (pack) und zurück (unpack)
#[derive(Default)]
pub struct Holder {
    texts: HashMap<String, String>,
}

impl Holder {
    pub fn pack(&mut self, v: &Value) -> Value {
        match v {
            Value::String(s) if s.encode_utf16().count() > LONG || s.starts_with(MARK) => {
                let m = format!("{MARK}s{}.{}", sum53(s), s.encode_utf16().count());
                self.texts.insert(m.clone(), s.clone());
                Value::String(m)
            }
            Value::Array(a) => Value::Array(a.iter().map(|x| self.pack(x)).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), self.pack(x))).collect()),
            _ => v.clone(),
        }
    }
    pub fn pack_list(&mut self, l: &[Value]) -> Vec<Value> {
        l.iter().map(|x| self.pack(x)).collect()
    }
    pub fn unpack(&self, v: Value) -> Value {
        match v {
            Value::String(s) if s.starts_with(MARK) && s[MARK.len()..].starts_with('s') => Value::String(self.texts.get(&s).cloned().unwrap_or(s)),
            Value::Array(a) => Value::Array(a.into_iter().map(|x| self.unpack(x)).collect()),
            Value::Object(o) => Value::Object(o.into_iter().map(|(k, x)| (k, self.unpack(x))).collect::<Map<_, _>>()),
            v => v,
        }
    }
}

fn has_links(list: &[Value]) -> bool {
    list.iter().any(lc::is_linked)
}

/// Nach einer Aktion, bevor sie ein Rückgängig-Schritt wird (sync_after_action in linkedw.rs). Meldungen zurück
pub fn sync_after(p: &mut Project, before: &[Value]) -> Vec<Msg> {
    let a = p.active;
    let any = p.shapes().iter().any(|s| shapes::truthy(s.get("link")) || shapes::truthy(s.get("linkFrame"))) || p.beds.iter().enumerate().any(|(i, l)| i != a && has_links(l));
    if !any {
        return Vec::new();
    }
    let mut h = Holder::default();
    let mut list = h.pack_list(p.shapes());
    let before = h.pack_list(before);
    let others: Vec<Vec<Value>> = p.beds.iter().enumerate().filter(|(i, _)| *i != a).map(|(_, l)| h.pack_list(l)).collect();
    let r = lc::sync_links(&mut list, &before, &others);
    if r.changed {
        *p.shapes_mut() = list.into_iter().map(|s| h.unpack(s)).collect();
    }
    let mut out = Vec::new();
    if r.blocked > 0.0 {
        out.push(Msg::new("link.blocked"));
    }
    if r.orphaned > 0.0 {
        out.push(Msg::nums("link.orphaned", &[("n", r.orphaned)]));
    }
    out
}

/// Nach Rückgängig/Wiederholen: Kopien folgen Originalen, die auf einem anderen Bett liegen (refresh_shown)
pub fn refresh_shown(p: &mut Project) -> bool {
    if !has_links(p.shapes()) {
        return false;
    }
    let a = p.active;
    let mut h = Holder::default();
    let mut lists: Vec<Vec<Value>> = p.beds.iter().map(|l| h.pack_list(l)).collect();
    if !lc::refresh_links(&mut lists, a, true) {
        return false;
    }
    let got = std::mem::take(&mut lists[a]);
    *p.shapes_mut() = got.into_iter().map(|s| h.unpack(s)).collect();
    true
}

/// Projekt geöffnet: nur saubere Verknüpfungen behalten (cleanChecked je Liste)
pub fn clean_project(p: &mut Project) {
    for l in p.beds.iter_mut() {
        if l.iter().any(|s| s.get("link").is_some() || s.get("linkFrame").is_some()) {
            lc::clean_links(l);
        }
    }
}

/// Generator neu gelaufen (lk_relink / relinkChecked): Kopien, die die alten Teile zeigten, zeigen jetzt die neuen – in
/// allen Listen (Betten). Rust bekommt 2·n+16 neue Kennungen mit wie in linkRust.ts. false = nichts verknüpft
pub fn relink_generated(lists: &mut [Vec<Value>], old: &[Value], made: &[Value], mut new_id: impl FnMut() -> String) -> bool {
    if !lists.iter().any(|l| has_links(l)) {
        return false;
    }
    let n = lists.iter().map(Vec::len).sum::<usize>() + made.len();
    let ids: Vec<String> = (0..2 * n + 16).map(|_| new_id()).collect();
    let mut h = Holder::default();
    let mut packed: Vec<Vec<Value>> = lists.iter().map(|l| h.pack_list(l)).collect();
    let (old, made) = (h.pack_list(old), h.pack_list(made));
    if lc::relink_run(&mut packed, &old, &made, &ids).is_err() {
        return false;
    }
    for (l, p) in lists.iter_mut().zip(packed) {
        *l = p.into_iter().map(|s| h.unpack(s)).collect();
    }
    true
}

/// Frisch gemachte Kopien (clones von sources, gleiche Reihenfolge) als verknüpft markieren (linkClones)
pub fn mark_linked(sources: &[Value], clones: &mut [Value]) {
    for (c, s) in clones.iter_mut().zip(sources) {
        let Some(o) = c.as_object_mut() else { continue };
        o.shift_remove("linkFrame");
        o.shift_remove("gen");
        o.shift_remove("ngOut");
        o.shift_remove(crate::patterns::ARR);
        let of = if lc::is_linked(s) { s["link"]["of"].clone() } else { s.get("id").cloned().unwrap_or(Value::Null) };
        let mut l = Map::new();
        l.insert("of".into(), of);
        o.insert("link".into(), Value::Object(l));
    }
}

fn truthy_str(s: &Value, k: &str) -> Option<String> {
    s.get(k).filter(|v| shapes::truthy(Some(v))).map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))
}

/// Verknüpfte Kopien einer Auswahl: lose Formen werden erst zu einem Teil gruppiert (lk_prepare). Ändert die Formen
pub fn prepare(list: &mut [Value], sel: &Sel, gid: String) -> Vec<Msg> {
    let loose: Vec<usize> = sel.iter().copied().filter(|&i| list.get(i).is_some_and(|s| !shapes::truthy(s.get("groupId")) && !lc::is_linked(s))).collect();
    if sel.len() > 1 && loose.len() > 1 {
        for i in loose {
            list[i]["groupId"] = Value::String(gid.clone());
        }
        return vec![Msg::new("link.grouped")];
    }
    Vec::new()
}

/// Einheit einer Form (Gruppe zählt einmal) wie unit_key
fn unit_key(s: &Value) -> String {
    match truthy_str(s, "groupId") {
        Some(g) => format!("g:{g}"),
        None => format!("i:{}", truthy_str(s, "id").unwrap_or_default()),
    }
}

/// „Verknüpft duplizieren“ (Alt+Strg+D): Kopien 5 mm daneben, die Kopien ausgewählt
pub fn duplicate_linked(list: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64) -> Vec<Msg> {
    if sel.is_empty() {
        return vec![Msg::new("dup.selectFirst")];
    }
    let gid = format!("grp-{}", crate::edit::new_id(seed));
    let mut out = prepare(list, sel, gid);
    let src: Vec<Value> = sel.iter().filter_map(|&i| list.get(i).cloned()).collect();
    let made = linked_copies(&src, 1.0, seed);
    let k: BTreeSet<String> = made.iter().map(unit_key).collect();
    let start = list.len();
    list.extend(made);
    *sel = (start..list.len()).collect();
    out.push(Msg::new("link.made").var("n", k.len().to_string()));
    out
}

/// want Sätze verknüpfter Kopien, Satz i 5 mm × i daneben (wie dupwin::copies, mit markLinked)
pub fn linked_copies(src: &[Value], want: f64, seed: &mut u64) -> Vec<Value> {
    let mut out = Vec::new();
    let mut i = 1.0;
    while i <= want {
        let off = 5.0 * crate::project::MM_TO_PX * i;
        let mut set = crate::editcmd::make_copies(src, seed);
        for c in set.iter_mut() {
            shapes::translate_shape(c, off, -off);
            if let Some(o) = c.as_object_mut() {
                o.shift_remove("feat3d");
            }
        }
        mark_linked(src, &mut set);
        out.extend(set);
        i += 1.0;
    }
    out
}

/// Ausgewählte verknüpfte Kopien werden normale Formen (lk_unlink)
pub fn unlink(list: &mut [Value], sel: &Sel) -> Vec<Msg> {
    let mut n = 0;
    for &i in sel {
        if let Some(o) = list.get_mut(i).and_then(Value::as_object_mut) {
            if o.shift_remove("link").is_some() {
                n += 1;
            }
        }
    }
    vec![if n > 0 { Msg::new("link.unlinked").var("n", n.to_string()) } else { Msg::new("link.noneSelected") }]
}

/// Kennungen der Originale der Auswahl (ein gewähltes Original zählt selbst)
fn roots_of<'a>(it: impl Iterator<Item = &'a Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for s in it {
        let r = if lc::is_linked(s) { s["link"]["of"].clone() } else { s.get("id").cloned().unwrap_or(Value::Null) };
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out
}
fn id_v(s: &Value) -> Value {
    s.get("id").cloned().unwrap_or(Value::Null)
}
fn gid_of(s: &Value) -> Option<Value> {
    s.get("groupId").filter(|g| shapes::truthy(Some(g))).cloned()
}

/// Original(e) der gewählten Kopien wählen (lk_select_original). Err(i) = Original liegt auf Bett i, None = nirgends
pub fn select_original(p: &Project, sel: &Sel) -> Result<Sel, Msg> {
    let list = p.shapes();
    let copies: Vec<&Value> = sel.iter().filter_map(|&i| list.get(i)).filter(|s| lc::is_linked(s)).collect();
    if copies.is_empty() {
        return Err(Msg::new("link.noneSelected"));
    }
    let roots = roots_of(copies.into_iter());
    let here: Vec<&Value> = list.iter().filter(|s| roots.contains(&id_v(s))).collect();
    if here.is_empty() {
        return Err(Msg::new("link.originalElsewhere").var("bed", String::new()));
    }
    let groups: Vec<Value> = here.iter().filter_map(|s| gid_of(s)).collect();
    Ok(list.iter().enumerate().filter(|(_, s)| roots.contains(&id_v(s)) || gid_of(s).is_some_and(|g| groups.contains(&g))).map(|(i, _)| i).collect())
}

/// Bett, auf dem eines der Originale der gewählten Kopien liegt (link_lists in der App: Bett vorn/hinten → Bett)
pub fn original_bed(p: &Project, sel: &Sel) -> Option<usize> {
    let roots = roots_of(sel.iter().filter_map(|&i| p.shapes().get(i)).filter(|s| lc::is_linked(s)));
    p.beds.iter().position(|l| l.iter().any(|s| roots.contains(&id_v(s))))
}

/// Original(e) und alle verknüpften Kopien auf diesem Bett wählen (lk_select_family)
pub fn select_family(list: &[Value], sel: &Sel) -> Result<Sel, Msg> {
    let chosen: Vec<&Value> = sel.iter().filter_map(|&i| list.get(i)).collect();
    let roots = roots_of(chosen.iter().copied());
    let fam: Vec<usize> = list.iter().enumerate().filter(|(_, s)| roots.contains(&id_v(s)) || (lc::is_linked(s) && roots.contains(&s["link"]["of"]))).map(|(i, _)| i).collect();
    if fam.len() <= chosen.len() && !chosen.iter().any(|s| lc::is_linked(s)) && !fam.iter().any(|&i| lc::is_linked(&list[i])) {
        return Err(Msg::new("link.noneSelected"));
    }
    let groups: Vec<Value> = fam.iter().filter_map(|&i| gid_of(&list[i])).collect();
    let ids: Sel = list.iter().enumerate().filter(|(i, s)| fam.contains(i) || gid_of(s).is_some_and(|g| groups.contains(&g))).map(|(i, _)| i).collect();
    Ok(ids)
}

/// Ids der Originale, auf die Kopien in allen Betten zeigen (referencedIds)
pub fn referenced(p: &Project) -> BTreeSet<String> {
    p.beds.iter().flatten().filter(|s| lc::is_linked(s)).filter_map(|s| s["link"]["of"].as_str().map(String::from)).collect()
}

/// Kontextmenü: (Kopien, Originale) in der Auswahl (lk_state)
pub fn state(p: &Project, sel: &Sel) -> (usize, usize) {
    let refs = referenced(p);
    let (mut c, mut o) = (0, 0);
    for s in sel.iter().filter_map(|&i| p.shapes().get(i)) {
        if lc::is_linked(s) {
            c += 1;
        }
        if s.get("id").and_then(Value::as_str).is_some_and(|id| refs.contains(id)) {
            o += 1;
        }
    }
    (c, o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn checksum_like_link_rust_ts() {
        // Werte aus sum53 in linkRust.ts (node)
        assert_eq!(sum53(""), "wvjl67o803");
        assert_eq!(sum53(&format!("data:image/png;base64,{}", "A".repeat(600))), "1i2o24ecw4e");
        assert_eq!(sum53("äöü€😀"), "x0b3n9kgj2");
        let mut h = Holder::default();
        let long = "B".repeat(600);
        let v = json!({ "id": "a", "src": long, "n": [1, "x"] });
        let p = h.pack(&v);
        assert!(p["src"].as_str().unwrap().starts_with(MARK) && p["src"].as_str().unwrap().ends_with(".600"));
        assert_eq!(p["n"], v["n"]);
        assert_eq!(h.unpack(p), v);
    }

    fn rect(id: &str, x: f64) -> Value {
        json!({ "id": id, "type": "rect", "x": x, "y": 0, "w": 20, "h": 10, "rotation": 0 })
    }

    /// Verknüpft duplizieren, dann das Original ändern: die Kopie folgt; eine Kopie ändern geht nicht
    #[test]
    fn copies_follow_the_original() {
        let mut p = Project::empty();
        p.shapes_mut().push(rect("a", 0.0));
        let mut sel: Sel = [0].into();
        let mut seed = 7;
        let before = p.shapes().to_vec();
        let msgs = duplicate_linked(p.shapes_mut(), &mut sel, &mut seed);
        assert_eq!(msgs.last().unwrap().key, "link.made");
        assert!(sync_after(&mut p, &before).is_empty());
        let c = p.shapes()[1].clone();
        assert_eq!(c["link"]["of"], "a");
        assert!(c["link"].get("m").is_some() && c["link"].get("h").is_some(), "{c}");
        assert_eq!(state(&p, &[0, 1].into()), (1, 1));
        // Original breiter: Kopie folgt
        let before = p.shapes().to_vec();
        p.shapes_mut()[0]["w"] = json!(40);
        assert!(sync_after(&mut p, &before).is_empty());
        assert_eq!(p.shapes()[1]["w"], json!(40));
        assert_eq!(p.shapes()[1]["x"], json!(10.0));
        // Kopie verbreitern: wird zurückgebaut (blocked)
        let before = p.shapes().to_vec();
        p.shapes_mut()[1]["w"] = json!(5);
        let m = sync_after(&mut p, &before);
        assert_eq!(m[0].key, "link.blocked");
        assert_eq!(p.shapes()[1]["w"], json!(40));
        // Kopie verschieben: frei
        let before = p.shapes().to_vec();
        shapes::translate_shape(&mut p.shapes_mut()[1], 30.0, 0.0);
        assert!(sync_after(&mut p, &before).is_empty());
        assert_eq!(p.shapes()[1]["x"], json!(40.0));
        // Familie wählen, Original wählen
        assert_eq!(select_family(p.shapes(), &[1].into()).unwrap(), [0, 1].into());
        assert_eq!(select_original(&p, &[1].into()).unwrap(), [0].into());
        // Original weg: Kopie wird eine normale Form
        let before = p.shapes().to_vec();
        p.shapes_mut().remove(0);
        let m = sync_after(&mut p, &before);
        assert_eq!(m[0].key, "link.orphaned");
        assert!(p.shapes()[0].get("link").is_none());
    }

    #[test]
    fn loose_shapes_are_grouped_first() {
        let mut l = vec![rect("a", 0.0), rect("b", 50.0)];
        let mut sel: Sel = [0, 1].into();
        let mut seed = 3;
        let m = duplicate_linked(&mut l, &mut sel, &mut seed);
        assert_eq!(m[0].key, "link.grouped");
        assert_eq!(l.len(), 4);
        assert!(l[0]["groupId"].as_str().unwrap().starts_with("grp-") && l[0]["groupId"] == l[1]["groupId"]);
        assert_eq!(l[2]["link"]["of"], "a");
        assert_eq!(m[1].vars[0].1, "1", "one part");
        assert_eq!(unlink(&mut l, &[2].into())[0].key, "link.unlinked");
        assert_eq!(unlink(&mut l, &[2].into())[0].key, "link.noneSelected");
    }
}
