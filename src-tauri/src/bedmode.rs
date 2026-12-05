//! MACHINE TYPE PER BED (beds.ts): every bed of a project has its own machine type (mill, laser, plasma, lathe,
//! plotter). Switching to a bed switches the program to its type; changing the type changes only the active bed.
//!
//! Here: read the types from a project file (old files have none: every bed takes the file's type) and find the
//! next bed of the same type (nesting puts the parts that did not fit on the next bed – never on a bed of another
//! machine). Called from the window as WebAssembly (`bed_modes_clean`, `bed_next_same`).

use serde_json::Value;

/// All machine types, in the order of the switch at the top. A new type only needs to be added here and in machineMode.ts
pub const MODES: [&str; 5] = ["mill", "laser", "plasma", "lathe", "plotter"];

/// Known machine type, or None
pub fn clean_mode(v: &Value) -> Option<&'static str> {
    let s = v.as_str()?;
    MODES.iter().copied().find(|m| *m == s)
}

/// Types of `n` beds from the bed list of a project file. A bed without a (known) type takes `fallback`
/// (the file's `machineMode`, or the type the program has now); an unknown fallback means mill.
pub fn clean_modes(list: &Value, n: usize, fallback: &Value) -> Vec<&'static str> {
    let fb = clean_mode(fallback).unwrap_or("mill");
    let n = n.min(10_000);
    (0..n)
        .map(|i| list.get(i).and_then(|b| b.get("mode")).and_then(clean_mode).unwrap_or(fb))
        .collect()
}

/// Next bed after `from` with the same type as `from` (None = there is none: make a new bed)
pub fn next_same(modes: &[String], from: usize) -> Option<usize> {
    let want = modes.get(from)?;
    (from + 1..modes.len()).find(|&j| modes[j] == *want)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn old_file_without_types_gives_every_bed_the_file_type() {
        let list = json!([{ "name": "", "done": false, "n": 3 }, { "name": "B", "done": true, "n": 0 }]);
        assert_eq!(clean_modes(&list, 2, &json!("laser")), vec!["laser", "laser"]);
    }

    #[test]
    fn each_bed_keeps_its_own_type() {
        let list = json!([{ "mode": "laser" }, { "mode": "plotter" }, { "mode": "mill" }, { "mode": "lathe" }, { "mode": "plasma" }]);
        assert_eq!(clean_modes(&list, 5, &json!("mill")), vec!["laser", "plotter", "mill", "lathe", "plasma"]);
    }

    #[test]
    fn unknown_or_missing_types_fall_back() {
        let list = json!([{ "mode": "router" }, { "mode": 3 }, {}, { "mode": null }, { "mode": "Laser" }]);
        assert_eq!(clean_modes(&list, 5, &json!("plasma")), vec!["plasma"; 5]);
        // no usable fallback either (very old file without machineMode): mill
        assert_eq!(clean_modes(&list, 2, &json!("xyz")), vec!["mill", "mill"]);
        assert_eq!(clean_modes(&list, 1, &Value::Null), vec!["mill"]);
    }

    #[test]
    fn list_shorter_than_beds_or_not_a_list() {
        // no bed list at all (one bed made from all shapes)
        assert_eq!(clean_modes(&Value::Null, 1, &json!("lathe")), vec!["lathe"]);
        assert_eq!(clean_modes(&json!([{ "mode": "laser" }]), 3, &json!("mill")), vec!["laser", "mill", "mill"]);
        assert_eq!(clean_modes(&json!({ "mode": "laser" }), 1, &json!("mill")), vec!["mill"]);
        assert!(clean_modes(&json!([]), 0, &json!("mill")).is_empty());
    }

    #[test]
    fn next_bed_of_the_same_type() {
        let m = s(&["laser", "plotter", "mill", "laser", "plasma", "laser"]);
        assert_eq!(next_same(&m, 0), Some(3)); // skips the plotter and the mill
        assert_eq!(next_same(&m, 3), Some(5));
        assert_eq!(next_same(&m, 5), None); // last laser bed: a new one is needed
        assert_eq!(next_same(&m, 1), None); // only one plotter bed
        assert_eq!(next_same(&m, 9), None); // out of range
        assert_eq!(next_same(&s(&["mill", "mill"]), 0), Some(1)); // all beds the same type: as before, the next bed
    }
}
