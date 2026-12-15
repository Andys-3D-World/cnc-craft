//! Windows: Programm-Symbol und Angaben in die .exe legen. Auf macOS und Linux stehen sie im Paket (tauri.conf.json).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../package.json");
        let pkg = std::fs::read_to_string("../package.json").unwrap_or_default();
        // "version": "0.5.2" – ohne JSON-Bibliothek, es ist der erste Eintrag mit diesem Namen
        let ver = pkg.split("\"version\"").nth(1).and_then(|r| r.split('"').nth(1)).unwrap_or("0.0.0").to_string();
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../src-tauri/icons/icon.ico").set("ProductName", "CNC Craft").set("FileDescription", "CNC Craft").set("CompanyName", "Andys 3D World");
        r.set("FileVersion", &ver).set("ProductVersion", &ver);
        r.compile().expect("Windows resources");
    }
}
