/**
 * BAUSTEINE FÜR SCHWEBENDE WERKZEUG-FENSTER (Editor: Anordnen, Perforieren, Vereinfachen …).
 * Ein Fenster beschreibt seinen Inhalt als Liste; ohne Schalter „Rust“ wird daraus HTML (wie bisher), mit Schalter
 * zeichnet Rust dieselbe Liste (src-ui/toolform.rs). Das Fenster liest die Felder danach wie gewohnt über ihre Kennungen.
 * Texte kommen nur als Text (maskiert) in die Oberfläche; `icon` ist ein eigenes SVG aus icons.ts.
 */
import { rowCss, checkCss } from "./toolPanel";

export type TItem =
  | { k: "hint"; text: string; size?: string }
  | { k: "warnBox"; text: string }
  | { k: "num"; label: string; id: string; value?: string; min?: string; max?: string; step: string; unit?: string; w?: string; cls?: string }
  | { k: "select"; label: string; id: string; w: string; cls?: string; opts: [string, string, boolean?][] }
  | { k: "check"; label: string; id: string; on: boolean; tip?: string; wrap?: "b" | "i" }
  | { k: "btn"; id: string; text: string; cls: string; style?: string; icon?: string }
  | { k: "range"; id: string; min: string; max: string; step: string; value: string }
  | { k: "group"; id?: string; style: string; items: TItem[] }
  | { k: "canvas"; id: string; w: string; h: string; style: string }
  | { k: "mark"; n: number; title: string; sub?: string; step: string; read: string }
  | { k: "textarea"; id: string; rows: string; style: string; ph: string; value: string }
  | { k: "font"; label: string; id: string };

const esc = (s: string) => s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
const at = (name: string, v: string | undefined) => (v === undefined ? "" : ` ${name}="${esc(v)}"`);

/** Die Liste als HTML (Fenster ohne Schalter „Rust“) */
export function itemsHtml(items: TItem[]): string {
  return items.map(i => {
    switch (i.k) {
      case "hint": return `<div style="font-size:${i.size ?? "0.8rem"};color:var(--text-muted);">${esc(i.text)}</div>`;
      case "warnBox": return `<div style="font-size:0.8rem;padding:8px;border-radius:8px;border:1px solid var(--lt-amber,#ffb454);color:var(--lt-amber,#ffb454);">${esc(i.text)}</div>`;
      case "num": return `<label style="${rowCss}">${esc(i.label)}<input id="${i.id}" type="number"${at("data-unit", i.unit)}${at("class", i.cls)}${at("value", i.value)}${at("min", i.min)}${at("max", i.max)} step="${i.step}" style="width:${i.w ?? "90px"};"></label>`;
      case "select": return `<label style="${rowCss}">${esc(i.label)}<select id="${i.id}"${at("class", i.cls)} style="width:${i.w};">`
        + i.opts.map(([v, l, sel]) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(l)}</option>`).join("") + `</select></label>`;
      case "check": {
        const text = i.wrap ? `<${i.wrap}>${esc(i.label)}</${i.wrap}>` : esc(i.label);
        return `<label style="${checkCss}"${at("title", i.tip)}><input id="${i.id}" type="checkbox"${i.on ? " checked" : ""}> ${text}</label>`;
      }
      case "btn": return `<button id="${i.id}" type="button" class="${i.cls}"${at("style", i.style)}>${i.icon ?? ""}${esc(i.text)}</button>`;
      case "range": return `<input id="${i.id}" type="range" min="${i.min}" max="${i.max}" step="${i.step}" value="${i.value}">`;
      case "group": return `<div${at("id", i.id)} style="${i.style}">${itemsHtml(i.items)}</div>`;
      case "canvas": return `<canvas id="${i.id}" width="${i.w}" height="${i.h}" style="${i.style}"></canvas>`;
      case "mark": return `<div style="display:flex;flex-direction:column;gap:6px;padding:8px;border:1px solid var(--border-color);border-radius:8px;">
      <div style="font-size:0.85rem;font-weight:600;">${esc(i.title)}${i.sub ? ` <span style="font-weight:400;color:var(--text-muted);">${esc(i.sub)}</span>` : ""}</div>
      <div style="display:flex;gap:6px;align-items:center;">
        <label style="font-size:0.8rem;">X <input id="pc-x${i.n}" type="number" data-unit="mm" step="${i.step}" style="width:72px;"></label>
        <label style="font-size:0.8rem;">Y <input id="pc-y${i.n}" type="number" data-unit="mm" step="${i.step}" style="width:72px;"></label>
        <button id="pc-read${i.n}" type="button" class="btn-secondary" style="flex:1;">${esc(i.read)}</button>
      </div>
    </div>`;
      case "textarea": return `<textarea id="${i.id}" rows="${i.rows}" style="${i.style}" placeholder="${esc(i.ph)}">${esc(i.value)}</textarea>`;
      case "font": return `<label style="display:flex;flex-direction:column;gap:3px;font-size:0.85rem;">${esc(i.label)}<div id="${i.id}"></div></label>`;
    }
  }).join("");
}
