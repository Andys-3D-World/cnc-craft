// The tests' own reference for reading the laser test card (the program reads it only in Rust, src-wasm/tcread.rs): the former
// window copies (removed from src/testCard.ts on 9.12.2026).
import type { ReadCell } from "../src/testCard.ts";

export function readCells(shapes: any[], panel: string): ReadCell[] {
  const seen = new Map<string, ReadCell>();
  const n = (v: any, min: number, max: number) => { const x = Number(v); return Number.isFinite(x) && x >= min && x <= max ? x : NaN; };
  for (const s of shapes) {
    const c = s?.cardCell, o = s?.laserOverride;
    if (!c || !o || c.p !== panel) continue;
    const power = n(o.power, 0, 100), speed = n(o.speed, 1, 100000), interval = n(o.interval, 0.01, 10), r = n(c.r, 0, 99), col = n(c.c, 0, 99);
    if ([power, speed, interval, r, col].some(Number.isNaN)) continue;
    const v = Number(c.v), scan = Number(o.scanMm), z = Number(o.zOff);
    seen.set(`${r}|${col}`, { r, c: col, power, speed, interval, air: o.air === true,
      ...(Number.isFinite(v) ? { v } : {}), ...(Number.isFinite(scan) ? { scanMm: scan } : {}), ...(Number.isFinite(z) ? { zOff: z } : {}) });
  }
  return [...seen.values()].sort((a, b) => a.r - b.r || a.c - b.c);
}

export function presetFromCell(cell: ReadCell, kind: "engrave" | "cut", o: { material: string; thickness: number }, name: string, note: string, interval?: ReadCell): Record<string, unknown> {
  return {
    name, mode: kind === "engrave" ? "fill" : "line", power: cell.power, speed: cell.speed, fillPower: cell.power, fillSpeed: cell.speed,
    passes: 1, interval: interval?.v ?? cell.interval, angle: 0, air: cell.air, leadIn: 0,
    material: String(o.material).slice(0, 60), thickness: o.thickness, notes: note
  };
}

export function presetName(material: string, thickness: number, kindText: string, cell: ReadCell): string {
  const m = material.trim() || "?";
  return `${m} ${thickness > 0 ? thickness + " mm " : ""}${kindText} ${cell.power} % ${cell.speed} mm/min`.slice(0, 120);
}
