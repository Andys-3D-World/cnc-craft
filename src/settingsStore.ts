/**
 * EINSTELLUNGEN ÜBER UPDATES RETTEN
 *
 * Alle Einstellungen (Werkzeuge, Laser-Ebenen, Plasma-Schnitte, Maschine, Sprache, Bett, Fenster …)
 * liegen im localStorage unter Schlüsseln mit "cnc_craft_". Der bleibt bei Updates normalerweise
 * erhalten – aber nicht immer (andere Herkunft der Seite nach einem Tauri-Update, `tauri dev`
 * gegen fertige App, gelöschter Webview-Speicher). Deshalb:
 *
 *   1. Beim Start (VOR allem anderen, siehe main.ts) wird die Einstellungs-Datei aus dem
 *      App-Datenordner gelesen (Rust: store.rs). Fehlt im localStorage ein Schlüssel, der in der
 *      Datei steht, wird er zurückgeholt. Was im localStorage steht, hat Vorrang.
 *      Ist die Datei kaputt, wird die neueste Tages-Sicherung genommen.
 *   2. Danach wird jede Änderung (setItem/removeItem) kurz gesammelt und als Ganzes in die Datei
 *      geschrieben (+ eine Sicherung pro Tag, 14 Tage).
 *
 * Konnte die Datei beim Start nicht gelesen werden, wird sie zur Sicherheit auch nicht
 * überschrieben – sonst könnten leere Standardwerte einen guten Stand ersetzen.
 *
 * Lesen, Zurückholen, Sammeln und Schreiben laufen in Rust (src-ui/setstore.rs). Hier bleibt nur das Anhängen an
 * Storage.prototype (das braucht `this`, um localStorage von sessionStorage zu unterscheiden).
 */
import { invoke } from "@tauri-apps/api/core";
import { loadRustUi, rustUiNow } from "./rustUi";

const PREFIX = "cnc_craft_";

/** Ordner der Einstellungs-Datei (für das Info-Fenster) */
export function settingsDir(): string { return rustUiNow()?.settings_dir() ?? ""; }
/** Wie viele Einträge beim Start aus der Datei zurückgeholt wurden */
export function settingsRestored(): number { return rustUiNow()?.settings_restored() ?? 0; }

/**
 * Beim Start aufrufen, bevor irgendein Teil Einstellungen liest.
 * Holt fehlende Einträge aus der Datei zurück. Gibt die Anzahl zurückgeholter Einträge zurück.
 */
export async function restoreSettings(): Promise<number> {
  const u = rustUiNow() ?? await loadRustUi();
  return u ? await u.settings_restore({ invoke }) : 0; // ohne Rust: nichts zurückholen, nichts schreiben
}

/** Jetzt in die Datei schreiben (nur wenn sich etwas geändert hat) */
export async function flushSettings(): Promise<void> { await rustUiNow()?.settings_flush(); }

/** Änderungen am localStorage beobachten und in die Datei spiegeln */
export function startSettingsMirror() {
  const u = rustUiNow();
  if (!u?.settings_writable()) return;
  const proto = Storage.prototype;
  const origSet = proto.setItem, origRemove = proto.removeItem;
  proto.setItem = function (this: Storage, k: string, v: string) {
    origSet.call(this, k, v);
    if (this === localStorage && String(k).startsWith(PREFIX)) u.settings_touched();
  };
  proto.removeItem = function (this: Storage, k: string) {
    origRemove.call(this, k);
    if (this === localStorage && String(k).startsWith(PREFIX)) u.settings_touched();
  };
  u.settings_mirror_start();
}
