/**
 * ERHABENE SCHRIFT MIT GRAT – Verschachtelung, Innenabstand, Tiefe und die Höhen rechnet nur Rust (deco.rs); hier die Typen
 *
 * Der V-Stichel fährt mit der Spitze genau auf dem Umriss, auf der Tiefe des Grundes. Seine Flanke schneidet dabei ein
 * „Dach“: Im Abstand d vom Rand steht das Material um d / tan(halber Winkel) höher, in der Mitte treffen sich die Flächen
 * zum Grat. Der Grund ringsum wird vorher mit einem Schaftfräser auf dieselbe Tiefe geräumt.
 */
export interface Pt { x: number; y: number }

export interface RidgeOpts { angle: number; tipDia: number; toolDia: number; maxDepth: number }
export interface RidgePlan { depth: number; full: number; flat: number; coneLimit: boolean }
