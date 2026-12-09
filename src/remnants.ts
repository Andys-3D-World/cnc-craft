/**
 * REMNANTS: saved material sheets with what is already cut out of them.
 *
 * The material sheet (stock.ts) remembers the used area of the sheet that lies on the machine now. A remnant is a
 * copy of that state under a name – "steel 3 mm, half sheet" – so the sheet can be taken off the machine and put
 * back weeks later: load the remnant and nesting, "Place on free spot" and the used-area check work on it again.
 *
 * Only the list is handled here (no page, no storage) – the list itself is kept by Rust (remnants.rs, with tests).
 */
export interface Remnant {
  name: string;
  mode: string;    // machine type the sheet belongs to: "mill" | "laser" | "plasma"
  w: number; h: number; cell: number;   // sheet size and grid size in mm
  used: string;    // used cells, run-length coded as in stock.ts (free, used, free …)
  percent: number; // used area in %
  thick?: number;  // sheet thickness in mm, if entered
  date: string;    // ISO date of saving
}

export const MAX_NAME = 60;
