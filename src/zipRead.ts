/**
 * ZIP lesen: passende Dateien entpacken, mit Grenzen für Anzahl und Größe (eine präparierte Datei darf den Speicher nicht
 * füllen). Gelesen und entpackt wird in Rust (src-wasm/zipread.rs, Befehle zip_list und zip_files); hier wird nur
 * gefragt, welche Dateien gewünscht sind. Fehler: "zip-invalid" (kein ZIP), "too-big" (zusammen zu viel), "no-rust".
 */
import { rustNowBin } from "./wasm/rustNow.ts";

export interface ZipEntry { name: string; data: Uint8Array }

function ask(cmd: string, data: Uint8Array): { head: any; body: ArrayBuffer } {
  const r = rustNowBin(cmd, data);
  if (!r) throw new Error("no-rust");
  if (typeof r.head?.err === "string") throw new Error(r.head.err);
  return r;
}

export async function unzipFiles(bytes: Uint8Array, want: (name: string) => boolean, o: { maxFiles?: number; maxFile?: number; maxTotal?: number } = {}): Promise<ZipEntry[]> {
  const { maxFiles = 200, maxFile = 20 * 1024 * 1024, maxTotal = 100 * 1024 * 1024 } = o;
  const list = ask("zip_list", bytes).head as { names: string[]; cand: boolean[] };
  const pick: number[] = [];
  list.names.forEach((n, i) => { if (list.cand[i] && want(n)) pick.push(i); });
  if (!pick.length) return [];
  const head = new TextEncoder().encode(JSON.stringify({ pick, maxFiles, maxFile, maxTotal }));
  const data = new Uint8Array(4 + head.length + bytes.length);
  new DataView(data.buffer).setUint32(0, head.length, true);
  data.set(head, 4);
  data.set(bytes, 4 + head.length);
  const r = ask("zip_files", data);
  const { names, sizes } = r.head as { names: string[]; sizes: number[] };
  const out: ZipEntry[] = [];
  let at = 0;
  names.forEach((name, i) => { out.push({ name, data: new Uint8Array(r.body, at, sizes[i]) }); at += sizes[i]; });
  return out;
}
