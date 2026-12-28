//! STECK-FAHRZEUGE: zwei Seitenwände mit Zapfen-Platten dazwischen, Achsen aus Rundholz und Räder, die sich drehen.
//! Maße der Formen in 1/100 der Länge, vorn ist rechts, der Boden liegt bei z = 0. Welt: x nach vorn, y nach hinten, z nach oben.
use crate::flatkit::{area_of, circle, cut, material, mirrored, ribbon, slot, soften, steps, tidy, turned, XY};
use crate::kit::{plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::motifs::gap;
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const KINDS: [&str; 12] = ["car", "racer", "van", "camper", "bus", "truck", "fire", "tractor", "loco", "wagon", "tanker", "tram"];
pub const WHEELS: [&str; 3] = ["disc", "holes", "spokes"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Länge der Seitenwand und Breite zwischen den Wänden
    pub l: f64,
    pub w: f64,
    pub wheel: String,
    /// Räder aus zwei Lagen
    pub twin: bool,
    /// Rundholz der Achsen
    pub rod: f64,
    /// Loch für eine Schnur vorn und hinten
    pub cord: bool,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
/// ein Rundholz: Mitte in der Seitenansicht, Anfang in y und Länge
#[derive(Clone, Debug, PartialEq)]
pub struct Rod {
    pub at: XY,
    pub y: f64,
    pub len: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Vehicle {
    pub pieces: Vec<Piece>,
    /// Feld für den Text auf jeder Seitenwand: Teil und x0, y0, x1, y1
    pub text: Vec<(usize, [f64; 4])>,
    pub rods: Vec<Rod>,
    pub size: V3,
}

/// Luft zwischen Wand und Rad und im Loch der Wand, damit sich die Achse dreht
const GAP: f64 = 0.8;
const TURN: f64 = 0.8;

/// Ecke mit Rundung
type Corner = [f64; 3];
/// Platte zwischen den Wänden: Name und Linie am Umriss, innen ist links
type Cross = (&'static str, XY, XY);
struct Shape {
    ring: Vec<Corner>,
    windows: Vec<Vec<Corner>>,
    /// gravierte Linien und Kreise (Mitte, Radius)
    lines: Vec<Vec<XY>>,
    lamps: Vec<Corner>,
    cross: Vec<Cross>,
    /// Boden über den Achsen, von x bis x
    floor: Option<XY>,
    /// Achsen: x und Radius; Räder mit Stollen
    axles: Vec<XY>,
    lugs: bool,
    field: [f64; 4],
}
fn shape(kind: &str) -> Shape {
    let base = Shape { ring: vec![], windows: vec![], lines: vec![], lamps: vec![], cross: vec![], floor: None, axles: vec![], lugs: false, field: [0.0; 4] };
    match kind {
        "bus" => Shape {
            ring: vec![[1.0, 4.5, 3.0], [99.0, 4.5, 3.0], [99.0, 27.0, 6.0], [95.0, 47.0, 5.0], [2.0, 47.0, 5.0], [1.0, 24.0, 6.0]],
            windows: (0..4).map(|i| 6.0 + 18.0 * i as f64).map(|x| vec![[x, 26.0, 1.2], [x + 15.0, 26.0, 1.2], [x + 15.0, 41.0, 1.2], [x, 41.0, 1.2]]).chain([vec![[78.0, 26.0, 1.2], [94.5, 26.0, 1.2], [91.5, 41.0, 1.2], [78.0, 41.0, 1.2]]]).collect(),
            lines: vec![vec![[4.0, 23.0], [96.0, 23.0]]],
            lamps: vec![[95.0, 17.0, 1.8]],
            cross: vec![("vehRoof", [95.0, 47.0], [2.0, 47.0]), ("vehFront", [99.0, 4.5], [99.0, 27.0]), ("vehBack", [1.0, 24.0], [1.0, 4.5])],
            floor: Some([1.0, 99.0]),
            axles: vec![[19.0, 9.5], [78.0, 9.5]],
            field: [28.0, 0.0, 69.0, 22.0],
            ..base
        },
        "truck" => Shape {
            ring: vec![[1.0, 6.0, 1.5], [99.0, 6.0, 3.0], [99.0, 23.0, 3.0], [94.0, 45.0, 4.0], [66.0, 45.0, 3.0], [66.0, 32.0, 2.0], [1.0, 32.0, 1.5]],
            windows: vec![vec![[74.0, 26.0, 1.2], [94.0, 26.0, 1.2], [90.5, 40.0, 1.5], [74.0, 40.0, 1.2]]],
            lines: vec![vec![[72.0, 12.0], [72.0, 42.0]], vec![[76.0, 22.0], [81.0, 22.0]]],
            lamps: vec![[90.0, 19.5, 1.8]],
            cross: vec![("vehRoof", [94.0, 45.0], [66.0, 45.0]), ("vehFront", [99.0, 6.0], [99.0, 23.0]), ("vehWall", [66.0, 45.0], [66.0, 20.0]), ("vehBack", [1.0, 32.0], [1.0, 6.0])],
            floor: Some([1.0, 99.0]),
            axles: vec![[14.0, 9.5], [35.5, 9.5], [82.0, 9.5]],
            field: [7.0, 0.0, 60.0, 29.5],
            ..base
        },
        "tractor" => Shape {
            ring: vec![[6.0, 12.0, 4.0], [97.0, 5.5, 3.0], [98.0, 33.0, 4.0], [94.0, 40.0, 5.0], [56.0, 43.0, 3.0], [53.0, 68.0, 3.0], [58.0, 73.0, 2.0], [57.0, 77.0, 1.5], [6.0, 77.0, 1.5], [5.0, 73.0, 1.5], [10.0, 68.0, 3.0], [8.0, 36.0, 4.0]],
            windows: vec![vec![[15.0, 47.0, 2.0], [49.0, 47.0, 2.0], [46.5, 67.0, 2.0], [16.5, 67.0, 2.0]]],
            lines: vec![vec![[84.0, 15.0], [84.0, 36.0]], vec![[88.0, 15.0], [88.0, 35.5]]],
            lamps: vec![],
            cross: vec![("vehRoof", [57.0, 77.0], [6.0, 77.0]), ("vehHood", [94.0, 40.0], [56.0, 43.0]), ("vehFront", [97.0, 5.5], [98.0, 33.0]), ("vehFloor", [35.0, 9.93], [74.0, 7.14])],
            axles: vec![[25.0, 22.0], [81.0, 12.0]],
            lugs: true,
            field: [52.0, 19.0, 82.0, 33.0],
            ..base
        },
        "loco" => Shape {
            ring: vec![
                [1.0, 4.5, 1.5], [92.0, 4.5, 1.0], [99.5, 3.0, 1.0], [94.5, 17.0, 1.0], [94.5, 38.0, 3.0], [87.0, 38.0, 1.0], [87.0, 50.0, 1.5], [89.5, 55.0, 1.0], [89.5, 58.0, 1.0], [74.5, 58.0, 1.0], [74.5, 55.0, 1.0], [77.0, 50.0, 1.5],
                [77.0, 38.0, 1.0], [65.5, 38.0, 1.0], [65.5, 42.0, 4.5], [54.5, 42.0, 4.5], [54.5, 38.0, 1.0], [38.0, 38.0, 1.5], [38.0, 53.0, 1.5], [42.0, 55.0, 1.0], [41.0, 59.5, 1.5], [0.5, 59.5, 1.5], [0.0, 55.0, 1.0], [3.5, 53.0, 1.5], [3.5, 26.0, 1.0], [1.0, 26.0, 1.0],
            ],
            windows: vec![vec![[10.5, 33.0, 1.5], [31.0, 33.0, 1.5], [31.0, 47.5, 4.0], [10.5, 47.5, 4.0]]],
            lines: vec![vec![[50.0, 20.0], [50.0, 37.0]], vec![[71.0, 20.0], [71.0, 37.0]]],
            lamps: vec![],
            cross: vec![("vehRoof", [41.0, 59.5], [0.5, 59.5]), ("vehHood", [94.5, 38.0], [38.0, 38.0]), ("vehFront", [94.5, 17.0], [94.5, 38.0]), ("vehBack", [1.0, 26.0], [1.0, 4.5])],
            floor: Some([1.0, 94.5]),
            axles: vec![[14.0, 11.5], [40.0, 11.5], [63.0, 8.5], [82.0, 8.5]],
            field: [51.5, 0.0, 87.5, 34.0],
            ..base
        },
        "wagon" => Shape {
            ring: vec![[1.0, 7.0, 1.5], [99.0, 7.0, 1.5], [99.0, 40.0, 1.5], [1.0, 40.0, 1.5]],
            lines: vec![vec![[33.5, 26.0], [33.5, 38.0]], vec![[66.5, 26.0], [66.5, 38.0]]],
            cross: vec![("vehFront", [99.0, 7.0], [99.0, 40.0]), ("vehBack", [1.0, 40.0], [1.0, 7.0])],
            floor: Some([1.0, 99.0]),
            axles: vec![[22.0, 12.5], [78.0, 12.5]],
            field: [8.0, 0.0, 92.0, 36.5],
            ..base
        },
        "racer" => Shape {
            // flach, hinten ein kleiner Abschluss gegen den Wind
            ring: vec![[1.5, 4.5, 2.0], [97.0, 4.5, 3.0], [99.0, 11.0, 3.0], [92.0, 18.0, 6.0], [70.0, 24.5, 8.0], [55.0, 37.5, 9.0], [35.0, 38.5, 10.0], [12.0, 28.0, 5.0], [2.0, 31.0, 1.5], [1.0, 24.0, 4.0]],
            windows: vec![vec![[33.0, 24.0, 1.5], [63.0, 24.0, 1.5], [53.5, 33.0, 3.0], [37.0, 33.0, 3.0]]],
            lines: vec![vec![[31.0, 8.0], [31.0, 31.0]], vec![[65.0, 8.0], [65.0, 23.0]], vec![[4.0, 8.0], [9.0, 8.0]], vec![[89.0, 8.5], [95.0, 8.5]]],
            lamps: vec![[93.0, 13.0, 1.6]],
            cross: vec![("vehRoof", [55.0, 37.5], [35.0, 38.5]), ("vehRear", [35.0, 38.5], [12.0, 28.0])],
            floor: Some([1.5, 97.0]),
            axles: vec![[20.0, 10.0], [79.0, 10.0]],
            field: [32.5, 0.0, 60.5, 22.5],
            ..base
        },
        "van" => Shape {
            ring: vec![[1.0, 4.5, 2.0], [99.0, 4.5, 3.0], [99.0, 20.0, 4.0], [91.0, 26.0, 5.0], [79.0, 46.5, 6.0], [2.5, 47.5, 4.0], [1.0, 25.0, 5.0]],
            windows: vec![vec![[67.0, 27.0, 1.5], [87.0, 27.0, 1.5], [79.0, 41.0, 3.0], [67.0, 41.0, 1.5]]],
            lines: vec![vec![[63.5, 8.0], [63.5, 44.0]], vec![[88.5, 23.0], [66.5, 23.0], [66.5, 10.0]], vec![[69.0, 21.0], [73.0, 21.0]], vec![[33.0, 8.0], [33.0, 44.0]], vec![[6.0, 25.0], [33.0, 25.0]]],
            lamps: vec![[95.0, 17.0, 1.8]],
            cross: vec![("vehRoof", [79.0, 46.5], [2.5, 47.5]), ("vehFront", [99.0, 4.5], [99.0, 20.0]), ("vehBack", [1.0, 25.0], [1.0, 4.5])],
            floor: Some([1.0, 99.0]),
            axles: vec![[19.0, 9.5], [80.0, 9.5]],
            field: [7.0, 0.0, 60.0, 42.0],
            ..base
        },
        "camper" => Shape {
            // Wohnmobil: der Schlafplatz ragt über das Fahrerhaus
            ring: vec![[1.0, 4.5, 2.0], [99.0, 4.5, 3.0], [99.0, 18.5, 4.0], [91.0, 24.5, 4.0], [84.5, 37.0, 2.0], [96.5, 39.5, 3.0], [96.5, 53.0, 6.0], [2.0, 53.0, 3.0], [1.0, 28.0, 5.0]],
            windows: vec![
                vec![[72.0, 25.0, 1.5], [87.0, 25.0, 1.5], [81.0, 36.5, 2.0], [72.0, 36.5, 1.5]],
                vec![[10.0, 29.0, 2.0], [31.0, 29.0, 2.0], [31.0, 42.0, 2.0], [10.0, 42.0, 2.0]],
                vec![[54.0, 29.0, 2.0], [66.0, 29.0, 2.0], [66.0, 42.0, 2.0], [54.0, 42.0, 2.0]],
            ],
            lines: vec![vec![[36.0, 8.0], [36.0, 44.0], [49.5, 44.0], [49.5, 8.0]], vec![[46.0, 25.0], [46.0, 29.0]], vec![[69.0, 8.0], [69.0, 44.0]], vec![[4.0, 24.5], [36.0, 24.5]], vec![[49.5, 24.5], [69.0, 24.5]]],
            lamps: vec![[95.0, 15.5, 1.8]],
            cross: vec![("vehRoof", [96.5, 53.0], [2.0, 53.0]), ("vehFront", [99.0, 4.5], [99.0, 18.5]), ("vehBack", [1.0, 28.0], [1.0, 4.5])],
            floor: Some([1.0, 99.0]),
            axles: vec![[19.0, 9.5], [81.0, 9.5]],
            field: [29.0, 0.0, 70.0, 23.5],
            ..base
        },
        "fire" => Shape {
            // Löschfahrzeug: Leiter auf dem Dach und Blaulicht in der Seitenansicht
            ring: vec![
                [1.0, 5.0, 1.5], [99.0, 5.0, 3.0], [99.0, 25.0, 3.0], [96.0, 43.0, 4.0], [91.0, 43.0, 0.8], [90.0, 47.5, 1.5], [83.0, 47.5, 1.5], [82.0, 43.0, 0.8], [70.0, 43.0, 1.0], [70.0, 51.0, 1.5], [4.0, 51.0, 1.5],
                [4.0, 43.0, 0.8], [1.0, 43.0, 1.0],
            ],
            windows: vec![vec![[74.0, 26.0, 1.5], [95.0, 26.0, 1.5], [92.5, 37.0, 2.0], [74.0, 37.0, 1.5]]],
            lines: [
                vec![vec![[71.5, 9.0], [71.5, 40.0]], vec![[8.0, 45.0], [66.0, 45.0]], vec![[8.0, 49.0], [66.0, 49.0]]],
                (0..7).map(|i| 10.0 + 9.0 * i as f64).map(|x| vec![[x, 45.0], [x, 49.0]]).collect(),
                (0..3).map(|i| 7.0 + 21.0 * i as f64).map(|x| vec![[x, 25.5], [x + 19.0, 25.5], [x + 19.0, 36.5], [x, 36.5], [x, 25.5]]).collect(),
                (0..3).flat_map(|i| [29.2, 32.8].map(|z| vec![[7.0 + 21.0 * i as f64, z], [26.0 + 21.0 * i as f64, z]])).collect(),
            ]
            .concat(),
            lamps: vec![[90.0, 19.5, 1.8]],
            cross: vec![("vehRoof", [96.0, 43.0], [1.0, 43.0]), ("vehFront", [99.0, 5.0], [99.0, 25.0]), ("vehBack", [1.0, 43.0], [1.0, 5.0])],
            floor: Some([1.0, 99.0]),
            axles: vec![[19.0, 10.0], [81.0, 10.0]],
            field: [30.5, 0.0, 70.0, 24.5],
            ..base
        },
        "tanker" => Shape {
            // Kesselwagen zur Lok: Boden und Räder wie beim Wagen
            ring: vec![[1.0, 7.0, 1.5], [99.0, 7.0, 1.5], [99.0, 14.0, 1.0], [97.0, 15.0, 0.5], [97.0, 41.0, 11.0], [58.0, 41.0, 0.8], [58.0, 46.0, 1.5], [42.0, 46.0, 1.5], [42.0, 41.0, 0.8], [3.0, 41.0, 11.0], [3.0, 15.0, 0.5], [1.0, 14.0, 1.0]],
            lines: vec![vec![[21.0, 26.0], [21.0, 40.0]], vec![[79.0, 26.0], [79.0, 40.0]], vec![[44.0, 41.0], [56.0, 41.0]]],
            cross: vec![("vehTop", [97.0, 41.0], [3.0, 41.0]), ("vehFront", [97.0, 15.0], [97.0, 41.0]), ("vehBack", [3.0, 41.0], [3.0, 15.0])],
            floor: Some([1.0, 99.0]),
            axles: vec![[22.0, 12.5], [78.0, 12.5]],
            field: [23.0, 0.0, 77.0, 38.0],
            ..base
        },
        "tram" => Shape {
            // Straßenbahn: vorn und hinten gleich, oben der Bügel für den Strom
            ring: vec![
                [3.0, 4.0, 2.0], [97.0, 4.0, 2.0], [99.5, 20.0, 5.0], [96.0, 41.0, 6.0], [63.0, 41.0, 0.8], [60.0, 45.0, 0.8], [64.0, 49.5, 1.0], [36.0, 49.5, 1.0], [40.0, 45.0, 0.8], [37.0, 41.0, 0.8], [4.0, 41.0, 6.0],
                [0.5, 20.0, 5.0],
            ],
            windows: [vec![vec![[84.0, 22.0, 1.2], [96.0, 22.0, 2.0], [93.5, 35.0, 3.0], [84.0, 35.0, 1.2]], vec![[4.0, 22.0, 2.0], [16.0, 22.0, 1.2], [16.0, 35.0, 1.2], [6.5, 35.0, 3.0]]], (0..4).map(|i| 19.0 + 15.8 * i as f64).map(|x| vec![[x, 22.0, 1.2], [x + 13.2, 22.0, 1.2], [x + 13.2, 35.0, 1.2], [x, 35.0, 1.2]]).collect()].concat(),
            lines: vec![vec![[4.0, 19.0], [96.0, 19.0]], vec![[17.5, 7.0], [17.5, 38.0]], vec![[82.5, 7.0], [82.5, 38.0]]],
            lamps: vec![[95.5, 13.0, 1.4], [4.5, 13.0, 1.4]],
            cross: vec![("vehRoof", [96.0, 41.0], [4.0, 41.0]), ("vehFront", [97.0, 4.0], [99.5, 20.0]), ("vehBack", [0.5, 20.0], [3.0, 4.0])],
            floor: Some([2.5, 97.5]),
            axles: vec![[25.0, 7.2], [75.0, 7.2]],
            field: [31.0, 0.0, 69.0, 18.0],
            ..base
        },
        _ => Shape {
            ring: vec![[1.5, 4.5, 3.0], [98.5, 4.5, 3.0], [99.0, 17.0, 5.0], [95.0, 24.0, 6.0], [72.0, 27.0, 4.0], [58.0, 46.0, 8.0], [27.0, 46.0, 9.0], [13.0, 27.5, 6.0], [1.0, 25.0, 5.0]],
            windows: vec![vec![[18.5, 29.0, 1.5], [40.5, 29.0, 1.5], [40.5, 41.0, 1.5], [28.0, 41.0, 4.0]], vec![[45.5, 29.0, 1.5], [66.0, 29.0, 1.5], [57.0, 41.0, 4.0], [45.5, 41.0, 1.5]]],
            lines: vec![vec![[43.0, 8.0], [43.0, 43.0]], vec![[36.0, 25.5], [40.0, 25.5]], vec![[62.0, 25.5], [66.0, 25.5]]],
            lamps: vec![[94.0, 17.5, 2.0]],
            cross: vec![("vehRoof", [58.0, 46.0], [27.0, 46.0]), ("vehHood", [95.0, 24.0], [72.0, 27.0]), ("vehFront", [98.5, 4.5], [99.0, 17.0]), ("vehBack", [1.0, 25.0], [1.5, 4.5])],
            floor: Some([1.5, 98.5]),
            axles: vec![[21.0, 10.5], [78.0, 10.5]],
            field: [33.0, 0.0, 66.0, 24.0],
            ..base
        },
    }
}

/// Umriss mit einer eigenen Rundung an jeder Ecke; reicht eine Seite nicht, wird die Rundung kleiner
fn rounded(p: &[Corner], k: f64) -> Vec<XY> {
    let n = p.len();
    let at = |i: usize| [p[i % n][0] * k, p[i % n][1] * k];
    let mut out: Vec<XY> = vec![];
    for i in 0..n {
        let (a, b, c) = (at(i + n - 1), at(i), at(i + 1));
        let (la, lc) = ((a[0] - b[0]).hypot(a[1] - b[1]), (c[0] - b[0]).hypot(c[1] - b[1]));
        let (u, v) = ([(a[0] - b[0]) / la, (a[1] - b[1]) / la], [(c[0] - b[0]) / lc, (c[1] - b[1]) / lc]);
        let half = (u[0] * v[0] + u[1] * v[1]).clamp(-1.0, 1.0).acos() / 2.0;
        let far = (p[i][2] * k / half.tan()).min(0.48 * la.min(lc));
        let r = far * half.tan();
        if r < 0.05 || half > 1.55 {
            out.push(b);
            continue;
        }
        let mid = [u[0] + v[0], u[1] + v[1]];
        let ml = mid[0].hypot(mid[1]);
        let o = [b[0] + mid[0] / ml * r / half.sin(), b[1] + mid[1] / ml * r / half.sin()];
        let (s, e) = ([b[0] + u[0] * far, b[1] + u[1] * far], [b[0] + v[0] * far, b[1] + v[1] * far]);
        let a0 = (s[1] - o[1]).atan2(s[0] - o[0]);
        let mut da = (e[1] - o[1]).atan2(e[0] - o[0]) - a0;
        da -= (da / (2.0 * PI)).round() * 2.0 * PI;
        let m = ((steps(r) as f64 * da.abs() / (2.0 * PI)).ceil() as usize).max(2);
        out.extend((0..=m).map(|j| a0 + da * j as f64 / m as f64).map(|a| [o[0] + r * a.cos(), o[1] + r * a.sin()]));
    }
    out
}

/// Rad um den Ursprung: Radius, Loch für die Achse; dazu gravierte Ringe
fn wheel(o: &Opts, r: f64, lugs: bool) -> Result<(Multi, Vec<Vec<XY>>), String> {
    let hub = o.rod / 2.0 + (0.9 * o.t).max(4.0);
    let rim = r - (0.2 * r).max(3.5) - if lugs { 0.07 * r } else { 0.0 };
    let mut ring = circle([0.0, 0.0], r);
    if lugs {
        // Stollen: flache Kerben ringsum
        let n = ((2.0 * PI * r / 9.0).round() as usize).clamp(10, 40);
        let step = 2.0 * PI / n as f64;
        let low = r * 0.93;
        ring = (0..n)
            .flat_map(|i| {
                let a = i as f64 * step;
                let arc = |from: f64, to: f64, r: f64| (0..=4).map(move |j| a + step * (from + (to - from) * j as f64 / 4.0)).map(move |a| [r * a.cos(), r * a.sin()]);
                arc(0.0, 0.52, r).chain(arc(0.62, 0.90, low)).collect::<Vec<_>>()
            })
            .collect();
    }
    let mut holes = vec![area_of(circle([0.0, 0.0], o.rod / 2.0))];
    let (mid, wide) = ((hub + rim) / 2.0, rim - hub);
    let least = 5.0f64.max(o.tool + 0.5);
    if o.wheel == "holes" {
        let n = 6.0;
        let d = (wide - 1.0).min(2.0 * mid * (PI / n).sin() - 3.0f64.max(o.t * 0.7));
        if d >= least {
            holes.extend((0..6).map(|i| (i as f64 + 0.5) / n * 2.0 * PI).map(|a| area_of(circle([mid * a.cos(), mid * a.sin()], d / 2.0))));
        }
    } else if o.wheel == "spokes" && wide >= least {
        let n = 5;
        let web = 3.5f64.max(o.t * 0.9);
        for i in 0..n {
            // Feld zwischen zwei gleich breiten Speichen
            let (a0, a1) = (2.0 * PI * i as f64 / n as f64, 2.0 * PI * (i + 1) as f64 / n as f64);
            let side = |r: f64| (web / 2.0 / r).min(1.0).asin();
            let arc = |r: f64| (0..=24).map(move |j| a0 + side(r) + (a1 - a0 - 2.0 * side(r)) * j as f64 / 24.0).map(move |a| [r * a.cos(), r * a.sin()]);
            let q: Vec<XY> = arc(rim).chain(arc(hub).collect::<Vec<_>>().into_iter().rev()).collect();
            let q = tidy(soften(&q, (o.tool / 2.0).max(1.2), 0.0));
            if q.len() > 2 && material(&area_of(q.clone())) > 20.0 {
                holes.push(area_of(q));
            }
        }
    }
    let rings = if holes.len() == 1 { vec![0.76 * r, (hub + 1.0).min(0.6 * r)] } else { vec![] };
    Ok((plate(area_of(ring), &holes)?, rings.into_iter().map(|r| circle([0.0, 0.0], r)).collect()))
}

pub fn vehicle(o: &Opts) -> Result<Vehicle, String> {
    let small = || String::from("small");
    let sh = shape(&o.kind);
    let (k, t, tool) = (o.l / 100.0, o.t, o.tool);
    let ring = rounded(&sh.ring, k);
    // so weit liegt eine Platte vom Rand weg; an den Enden bleibt Platz für die nächste
    let edge = (1.2 * t).max(3.5);
    let end = edge + t + 1.5;
    let mut lines: Vec<(&'static str, XY, XY)> = vec![];
    if let Some(x) = sh.floor {
        // knapp über den Achsen
        let r = sh.axles.iter().map(|a| a[1]).fold(0.0, f64::max) * k;
        let z = r + o.rod / 2.0 + TURN / 2.0 + (0.8 * t).max(3.0) + (t + o.play) / 2.0;
        lines.push(("vehFloor", [x[0] * k + end, z], [x[1] * k - end, z]));
    }
    for (name, a, b) in &sh.cross {
        let (a, b) = ([a[0] * k, a[1] * k], [b[0] * k, b[1] * k]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let d = edge + t / 2.0;
        let p = |s: f64| [a[0] + u[0] * s - u[1] * d, a[1] + u[1] * s + u[0] * d];
        // die Rückwand der Kabine steht genau auf dem Boden, sonst überall gleich viel Rand
        if l - 2.0 * end >= (2.2 * t).max(9.0) {
            lines.push((name, p(end), p(l - end)));
        }
    }
    if lines.len() < 3 || o.w < 20.0 {
        return Err(small());
    }
    // Schlitze in den Wänden, dazu ihr Umfeld: dort dürfen keine Fenster und keine Gravur hin
    let (mut slots, mut keep, mut cross): (Vec<Multi>, Vec<Multi>, Vec<Piece>) = (vec![], vec![], vec![]);
    // das Dach hält alle Fenster gleich weit weg, auch neben den Schlitzen
    let mut band: Vec<Multi> = vec![];
    let (h, p) = ((t + o.play) / 2.0, o.play / 2.0);
    let web = (0.8 * t).max(3.0);
    for (name, a, b) in &lines {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let u = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        let ang = u[1].atan2(u[0]);
        let at = tabs(len, 42.0, t);
        for q in &at {
            slots.push(area_of(turned(slot(q[0] - p, -h, q[1] + p, h, tool, [true; 4]), ang, *a)));
            keep.push(area_of(turned(vec![[q[0] - p - web, -h - web], [q[1] + p + web, -h - web], [q[1] + p + web, h + web], [q[0] - p - web, h + web]], ang, *a)));
        }
        if *name == "vehRoof" {
            band.push(area_of(turned(vec![[-o.l, -h - web], [2.0 * o.l, -h - web], [2.0 * o.l, h + web], [-o.l, h + web]], ang, *a)));
        }
        let mut pegs = tenons([o.w, 0.0], [o.w, len], &at, t);
        pegs.extend(tenons([0.0, len], [0.0, 0.0], &at.iter().map(|q| [len - q[1], len - q[0]]).collect::<Vec<_>>(), t));
        let mut body = with_tenons(crate::flatkit::rect(0.0, 0.0, o.w, len), &pegs, tool)?;
        let mut eyes = vec![];
        if matches!(*name, "vehFront" | "vehBack") && len >= 16.0 {
            eyes.push(len / 2.0);
        }
        // ohne Platte vorn oder hinten kommt das Loch ans Ende des Bodens
        if *name == "vehFloor" && sh.floor.is_some() {
            eyes.extend([("vehBack", 7.0), ("vehFront", len - 7.0)].into_iter().filter(|e| !lines.iter().any(|l| l.0 == e.0 && (l.2[0] - l.1[0]).hypot(l.2[1] - l.1[1]) >= 16.0)).map(|e| e.1));
        }
        if o.cord && !eyes.is_empty() {
            body = cut(body, &eyes.iter().map(|y| area_of(circle([o.w / 2.0, *y], 2.5))).collect::<Vec<_>>())?;
        }
        // die Dicke geht nach außen
        let n = [u[1], -u[0]];
        let place = Place { o: [a[0] - n[0] * t / 2.0, 0.0, a[1] - n[1] * t / 2.0], u: [0.0, 1.0, 0.0], v: [u[0], 0.0, u[1]] };
        cross.push(Piece::new(name, body, vec![place]));
    }
    // Achsen: genug Holz ringsum und Abstand zu den Platten
    let hole = o.rod / 2.0 + TURN / 2.0;
    for a in &sh.axles {
        let c = [a[0] * k, a[1] * k];
        let near = lines.iter().map(|(_, a, b)| {
            let e = [b[0] - a[0], b[1] - a[1]];
            let s = (((c[0] - a[0]) * e[0] + (c[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
            (c[0] - a[0] - e[0] * s).hypot(c[1] - a[1] - e[1] * s)
        });
        if gap(&ring, c) < hole + web.min(3.0) || near.fold(f64::MAX, f64::min) < o.rod / 2.0 + t / 2.0 + 1.0 || a[1] * k < o.rod / 2.0 + 5.0 {
            return Err(small());
        }
        slots.push(area_of(circle(c, hole)));
        keep.push(area_of(circle(c, hole + web)));
    }
    // Fenster: was neben den Schlitzen Platz hat
    let mut holes = slots.clone();
    for w in &sh.windows {
        let rest = cut(area_of(rounded(w, k)), &keep.iter().chain(&band).cloned().collect::<Vec<_>>())?;
        let Some(big) = rest.into_iter().max_by(|a, b| material(&vec![a.clone()]).total_cmp(&material(&vec![b.clone()]))) else { continue };
        let q = tidy(soften(&big[0], (tool / 2.0).max(1.5), 0.0));
        if q.len() > 2 && material(&area_of(q.clone())) > 40.0 {
            holes.push(area_of(q.clone()));
            // Gravur bleibt neben den Fenstern
            keep.extend(crate::polyoffset::offset_polygon(&q, 1.0, 0.02).into_iter().map(area_of));
        }
    }
    let side = plate(area_of(ring.clone()), &holes)?;
    // Türen, Lampen, Linien
    let scale = |q: &Vec<XY>| q.iter().map(|q| [q[0] * k, q[1] * k]).collect::<Vec<_>>();
    let mut marks: Multi = sh.lines.iter().flat_map(|l| ribbon(&scale(l), 0.8)).collect();
    marks.extend(sh.lamps.iter().flat_map(|l| area_of(circle([l[0] * k, l[1] * k], l[2] * k))));
    let marks = if marks.is_empty() { marks } else { cut(marks, &keep)? };
    // Text: über dem Boden, nicht über gravierte Linien
    let mut f = sh.field.map(|v| v * k);
    if let Some((_, a, _)) = lines.iter().find(|l| l.0 == "vehFloor" && sh.floor.is_some()) {
        f[1] = a[1] + h + 2.0;
    }
    for s in &slots {
        let b = crate::flatkit::span(s);
        if b[0] < f[2] && b[2] > f[0] && b[1] > (f[1] + f[3]) / 2.0 {
            f[3] = f[3].min(b[1] - 1.5);
        }
    }
    let text = if f[3] - f[1] >= 5.0 { vec![(0, f), (1, [o.l - f[2], f[1], o.l - f[0], f[3]])] } else { vec![] };
    // liegt der Text auf einer Linie, fällt die Linie weg: sie gehört nur zum Fahrzeug ohne Namen
    let mut pieces = vec![
        Piece { marks: marks.clone(), ..Piece::new("vehSide", side.clone(), vec![Place::front([0.0, 0.0, 0.0])]) },
        Piece { marks: mirrored(&marks, o.l), ..Piece::new("vehSide", mirrored(&side, o.l), vec![Place { o: [o.l, o.w, 0.0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }]) },
    ];
    pieces.extend(cross);
    // Räder: gleiche zusammen; das zweite Brett sitzt außen
    let layers = if o.twin { 2 } else { 1 };
    let mut sizes: Vec<f64> = vec![];
    for a in &sh.axles {
        if !sizes.contains(&a[1]) {
            sizes.push(a[1]);
        }
    }
    for r in sizes {
        let (area, rings) = wheel(o, r * k, sh.lugs)?;
        let mut places = vec![];
        for a in sh.axles.iter().filter(|a| a[1] == r) {
            for i in 0..layers {
                let out = t + GAP + i as f64 * t;
                places.push(Place::front([a[0] * k, -out, r * k]));
                places.push(Place { o: [a[0] * k, o.w + out, r * k], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] });
            }
        }
        pieces.push(Piece { lines: rings.into_iter().map(|pts| crate::nameconnect::ScoreLine { pts, closed: true }).collect(), ..Piece::new("vehWheel", area, places) });
    }
    let out = t + GAP + layers as f64 * t;
    let rods = sh.axles.iter().map(|a| Rod { at: [a[0] * k, a[1] * k], y: -out, len: o.w + 2.0 * out }).collect();
    let b = crate::flatkit::span(&side);
    let low = sh.axles.iter().map(|a| (a[0] - a[1]) * k).fold(b[0], f64::min);
    let high = sh.axles.iter().map(|a| (a[0] + a[1]) * k).fold(b[2], f64::max);
    Ok(Vehicle { pieces, text, rods, size: [high - low, o.w + 2.0 * out, b[3]] })
}
/// Gravur mit dem Text zusammen: Linien, die unter dem Text liegen, fallen weg
pub fn with_text(marks: &Multi, field: [f64; 4], text: &Multi) -> Result<Multi, String> {
    if text.is_empty() {
        return Ok(marks.clone());
    }
    let b = crate::flatkit::span(text);
    let room = crate::flatkit::rect(b[0].max(field[0]) - 1.5, field[1], b[2].min(field[2]) + 1.5, field[3]);
    let mut m = if marks.is_empty() { vec![] } else { cut(marks.clone(), &[room])? };
    m.extend(text.iter().cloned());
    Ok(m)
}
/// ein Rundholz als Scheibe für die 3D-Ansicht: Umriss um den Ursprung und Lage
pub fn rod_place(r: &Rod) -> Place {
    Place { o: [r.at[0], r.y, r.at[1]], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    let (l, w) = match kind {
        "bus" => (190.0, 60.0),
        "truck" => (220.0, 64.0),
        "tractor" => (170.0, 50.0),
        "loco" => (210.0, 56.0),
        "wagon" => (150.0, 56.0),
        "racer" => (180.0, 60.0),
        "van" => (190.0, 64.0),
        "camper" => (200.0, 66.0),
        "fire" => (220.0, 64.0),
        "tanker" => (160.0, 56.0),
        "tram" => (240.0, 54.0),
        _ => (170.0, 60.0),
    };
    Opts { kind: kind.into(), l, w, wheel: "holes".into(), twin: false, rod: 6.0, cord: true, t: 4.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn corners_are_rounded_with_their_own_radius() {
        let r = rounded(&[[0.0, 0.0, 0.0], [10.0, 0.0, 2.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]], 2.0);
        assert!(r.contains(&[0.0, 0.0]) && !r.contains(&[20.0, 0.0]));
        // r = 4: die Ecke gibt 16 · (1 − π/4) ab
        assert!((material(&area_of(r)) - (400.0 - 16.0 * (1.0 - PI / 4.0))).abs() < 0.1);
    }

    #[test]
    fn every_vehicle_goes_together() {
        for kind in KINDS {
            for (k, t, wheel, rod, twin, tool) in [(1.0, 4.0, "holes", 6.0, false, 0.0), (1.0, 3.0, "spokes", 5.0, true, 0.0), (1.6, 6.0, "spokes", 8.0, true, 3.0), (1.3, 5.0, "disc", 8.0, false, 3.0), (2.2, 9.0, "holes", 10.0, false, 6.0)] {
                let d = defaults(kind);
                let o = Opts { l: d.l * k, w: d.w * k, t, rod, twin, wheel: wheel.into(), tool, ..d };
                let name = format!("{kind} {t}");
                let v = vehicle(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&v.pieces, t, 0.03), None, "{name}");
                for p in &v.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
                    assert!(p.marks.iter().flatten().flatten().all(|q| inside(&p.area, q[0], q[1])), "{name} {}", p.name);
                }
                // die Achsen laufen frei durch die Wände und stecken in den Rädern
                let axles = shape(kind).axles.len();
                assert_eq!(v.rods.len(), axles);
                let wheels: usize = v.pieces.iter().filter(|p| p.name == "vehWheel").map(|p| p.at.len()).sum();
                assert_eq!(wheels, axles * 2 * if twin { 2 } else { 1 });
                for r in &v.rods {
                    assert!(!inside(&v.pieces[0].area, r.at[0], r.at[1]) && inside(&v.pieces[0].area, r.at[0] + rod / 2.0 + TURN / 2.0 + 1.0, r.at[1]));
                    assert!((r.y + r.len - (o.w - r.y)).abs() < 1e-9);
                }
                // der Text liegt neben den Schlitzen und Fenstern auf Holz
                for (i, f) in &v.text {
                    for a in 0..=20 {
                        for b in 0..=6 {
                            let q = [f[0] + (f[2] - f[0]) * a as f64 / 20.0, f[1] + (f[3] - f[1]) * b as f64 / 6.0];
                            assert!(inside(&v.pieces[*i].area, q[0], q[1]), "{name} {q:?} {f:?}");
                        }
                    }
                }
                assert_eq!(v.text.len(), 2, "{name}");
                // vorn und hinten je ein Loch für die Schnur (beim Traktor nur vorn)
                let eyes = |v: &Vehicle| v.pieces.iter().filter(|p| p.name.starts_with("veh") && !["vehSide", "vehWheel"].contains(&p.name)).flat_map(|p| &p.area).map(|p| p.len() - 1).sum::<usize>();
                assert_eq!(eyes(&v), if kind == "tractor" { 1 } else { 2 }, "{name}");
                assert_eq!(eyes(&vehicle(&Opts { cord: false, ..o.clone() }).unwrap()), 0);
            }
        }
        assert!(vehicle(&Opts { l: 60.0, ..defaults("car") }).is_err());
    }

    /// Räder stehen auf dem Boden, und jedes Fahrzeug steht zwischen seinen Achsen: der Schwerpunkt der Wand liegt dort
    #[test]
    fn wheels_touch_the_ground_and_carry_the_body() {
        for kind in KINDS {
            let v = vehicle(&defaults(kind)).unwrap();
            for p in v.pieces.iter().filter(|p| p.name == "vehWheel") {
                let b = span(&p.area);
                for a in &p.at {
                    assert!((a.o[2] + b[1]).abs() < 0.25, "{kind}: {}", a.o[2] + b[1]);
                }
            }
            let side = &v.pieces[0].area;
            assert!(span(side)[1] > 1.5, "{kind}: the body drags on the ground");
            let b = span(side);
            let (mut m, mut n) = (0.0, 0.0);
            for i in 0..200 {
                for j in 0..100 {
                    let x = b[0] + (b[2] - b[0]) * (i as f64 + 0.5) / 200.0;
                    if inside(side, x, b[1] + (b[3] - b[1]) * (j as f64 + 0.5) / 100.0) {
                        (m, n) = (m + x, n + 1.0);
                    }
                }
            }
            let x = m / n;
            let (first, last) = v.rods.iter().fold((f64::MAX, 0.0f64), |b, r| (b.0.min(r.at[0]), b.1.max(r.at[0])));
            assert!(x > first + 8.0 && x < last - 8.0, "{kind}: {x} {first} {last}");
        }
    }
}
