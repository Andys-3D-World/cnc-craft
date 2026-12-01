/**
 * DOGBONES / MATERIALSTÄRKE – Zusammenfassung für den Rust-Zwilling (src-tauri/src/editops.rs)
 *
 * Was addDogbones/adjustThickness ergeben: je Form Kennung, Art, Pfade danach und ob noch Bézier-Knoten dran sind, dazu
 * die Markierungen und die Zählungen. Benutzt vom Test (tests/editOpsRust.test.ts) und beim Übernehmen (dogbone.ts,
 * thickness.ts), wo Rust dieselben Formen nachrechnet.
 */
import { shapeToPaths } from "../src/shapeTransform.ts";
import type { BoneResult } from "../src/editor/dogboneCore.ts";
import type { ThickResult } from "../src/editor/thicknessCore.ts";

const shapeSummary = (s: any) => ({ id: s.id ?? null, type: s.type ?? null, paths: shapeToPaths(s).map(p => ({ pts: p.pts.map(q => [q.x, q.y]), closed: p.closed })), bez: s.bez !== undefined });

export const boneSummary = (r: BoneResult) => ({ shapes: r.shapes.map(shapeSummary), marks: r.marks.map(m => ({ c: { x: m.c.x, y: m.c.y }, r: m.r })), corners: r.corners, tight: r.tight });

export const thickSummary = (r: ThickResult) => ({ shapes: r.shapes.map(shapeSummary), marks: r.marks.map(m => ({ pts: m.pts.map(q => ({ x: q.x, y: q.y })), kind: m.kind })),
  slots: r.slots, tabs: r.tabs, holes: r.holes, tight: r.tight });
