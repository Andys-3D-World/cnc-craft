/**
 * RE-IMPORT A DRAWING – choices for the window (placing a shape for the picture: placedShape in reimportMatch.ts). Carrying out the plan of reimportMatch.ts is done only in
 * Rust (reimportapply.rs, through applyInRust in reimportApplyRust.ts):
 * geometry comes from the file, everything set on a shape stays (milling mode, depth, tool, tabs, further operations,
 * laser layer, plasma cut, profile, group, bed and place); new shapes come in like a normal import; linked copies are
 * rebuilt from their originals. The lists given are not changed; the result holds new lists for what changed.
 */
import { type Plan } from "./reimportMatch.ts";

export interface Choices {
  /** which kinds are carried out */
  changed: boolean;
  added: boolean;
  gone: boolean;
  /** clusters that are left alone */
  skip: Set<number>;
  /** single entries that are left alone */
  off: Set<number>;
  /** "unclear" items: file shape to use (index), "gone" = remove; not in the map = leave as it is */
  unclear: Map<number, number | "gone">;
  /** file shapes that were only candidates and are still unused: insert as new */
  openNew: boolean;
}

/**
 * Gone shapes are only removed by default when it is certain that they came from the file as they are.
 * A file that has next to nothing in common with the drawing adds and removes nothing by default.
 */
export function defaultChoices(plan: Plan): Choices {
  return { changed: !plan.different, added: !plan.different, gone: !plan.different && plan.items.every(i => i.kind !== "gone" || plan.clusters[i.cluster]?.exact), skip: new Set(), off: new Set(), unclear: new Map(), openNew: false };
}

export interface ApplyResult {
  /** new lists, same order as given */
  lists: any[][];
  changed: boolean[];
  /** ids of changed and new shapes (to select) */
  touched: string[];
  done: { changed: number; added: number; removed: number; copies: number };
}
