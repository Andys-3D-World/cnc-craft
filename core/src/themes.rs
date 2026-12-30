//! THEMEN FÜR DIE DEKO-FENSTER IN RUST – gleiche Daten wie `src/themes.ts` (Formen, Verzierungen, Aufsätze, Landschaften
//! je Jahreszeit bzw. Fest; „Alle“ = alles aus allen Themen ohne Doppelte, in der Reihenfolge der Themen) und die
//! Auswahl wie `src/editor/themePicker.ts` (der bisherige Wert bleibt, wenn er in der neuen Liste steht, sonst der erste).
//! Der Vergleich mit themes.ts läuft im Vorschau-Fenster (gleiche Auswahllisten in beiden Fenstern).

/// Reihenfolge wie THEMES in themes.ts
pub const THEMES: [&str; 8] = ["christmas", "easter", "halloween", "spring", "summer", "autumn", "love", "all"];

/// Was zu einem Thema gehört (ohne den Himmel der Schattenbox – der steht in shadowbox.rs)
pub struct ThemeSet {
    pub shapes: &'static [&'static str],
    pub decos: &'static [&'static str],
    pub toppers: &'static [&'static str],
    pub scenes: &'static [&'static str],
}

/// THEME_SETS aus themes.ts
const SETS: [(&str, ThemeSet); 7] = [
    ("christmas", ThemeSet {
        shapes: &["ball", "star", "tree", "bell", "snowflake", "arch", "heart", "house", "bear", "penguin", "owl", "crown"],
        decos: &["stars", "flakes", "trees", "hearts", "dots", "mixed"],
        toppers: &["antlers", "bow", "cap"],
        scenes: &["trees", "village", "gifts", "hills"],
    }),
    ("easter", ThemeSet {
        shapes: &["egg", "bunny", "flower", "arch", "heart", "clover", "tulip"],
        decos: &["eggs", "flowers", "butterflies", "dots"],
        toppers: &["bunny", "bow", "flower"],
        scenes: &["easter", "spring", "hills"],
    }),
    ("halloween", ThemeSet {
        shapes: &["pumpkin", "ghost", "bat", "arch", "ball", "cat", "owl", "frog"],
        decos: &["bats", "pumpkins", "stars", "dots"],
        toppers: &["witch", "cat"],
        scenes: &["halloween", "hills"],
    }),
    ("spring", ThemeSet {
        shapes: &["flower", "butterfly", "egg", "arch", "heart", "clover", "cloud", "drop", "tulip", "frog"],
        decos: &["flowers", "butterflies", "hearts", "dots"],
        toppers: &["flower", "bow"],
        scenes: &["spring", "easter", "hills"],
    }),
    ("summer", ThemeSet {
        shapes: &["sun", "shell", "flower", "arch", "ball", "cloud", "drop", "fish", "whale", "strawberry"],
        decos: &["suns", "flowers", "stars", "dots"],
        toppers: &["flower", "bow"],
        scenes: &["summer", "hills"],
    }),
    ("autumn", ThemeSet {
        shapes: &["leaf", "acorn", "mushroom", "pumpkin", "arch", "ball", "apple", "house", "pear", "fox", "owl"],
        decos: &["leaves", "pumpkins", "dots"],
        toppers: &["leaves", "bow"],
        scenes: &["autumn", "hills"],
    }),
    ("love", ThemeSet {
        shapes: &["heart", "ball", "arch", "flower", "clover", "cat", "bear", "shield", "gem", "crown", "badge", "dog", "pig"],
        decos: &["hearts", "flowers", "dots", "stars"],
        toppers: &["bow", "flower"],
        scenes: &["spring", "hills"],
    }),
];

/// Aufsätze und Landschaften brauchen die nächsten Fenster (Anhänger, Schattenbox)
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub enum Key {
    Shapes,
    Decos,
    Toppers,
    Scenes,
}

fn pick(s: &ThemeSet, k: Key) -> &'static [&'static str] {
    match k {
        Key::Shapes => s.shapes,
        Key::Decos => s.decos,
        Key::Toppers => s.toppers,
        Key::Scenes => s.scenes,
    }
}

pub fn is_theme(v: &str) -> bool {
    THEMES.contains(&v)
}

/// Liste eines Themas wie themeList() in themes.ts (unbekanntes Thema: wie „alle“)
pub fn list(theme: &str, k: Key) -> Vec<&'static str> {
    if let Some((_, s)) = SETS.iter().find(|(n, _)| *n == theme) {
        return pick(s, k).to_vec();
    }
    let mut out: Vec<&'static str> = Vec::new();
    for (_, s) in &SETS {
        for v in pick(s, k) {
            if !out.contains(v) {
                out.push(v);
            }
        }
    }
    out
}

/// Wert nach dem Neubefüllen einer Auswahlliste (fillSelect): bleibt, wenn er dabei ist, sonst der erste Eintrag
pub fn keep(values: &[&str], current: &str) -> String {
    if values.contains(&current) { current.to_string() } else { values.first().map(|s| s.to_string()).unwrap_or_default() }
}
