//! ui-bindgen <eingabe.wasm> <ausgabe-ordner> <name>: Klebe-Code für den Browser (ES-Modul) erzeugen.
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 4 {
        eprintln!("usage: ui-bindgen <input.wasm> <out-dir> <name>");
        std::process::exit(2);
    }
    let mut b = wasm_bindgen_cli_support::Bindgen::new();
    b.input_path(PathBuf::from(&a[1])).out_name(&a[3]).typescript(true);
    if let Err(e) = b.web(true).and_then(|b| b.generate(PathBuf::from(&a[2]))) {
        eprintln!("ui-bindgen: {e:#}");
        std::process::exit(1);
    }
}
