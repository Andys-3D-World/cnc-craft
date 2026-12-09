/**
 * BÉZIER-KURVEN: Knoten → Punkte rechnet nur Rust (src-tauri/src/editmath.rs); hier bleiben Typ und kleine Helfer fürs
 * Zeichnen und Anfassen der Knoten (bezier.ts).
 */
import { type Pt } from "../shapeTransform.ts";

export interface BezNode { x: number; y: number; hi?: Pt; ho?: Pt; smooth?: boolean }
