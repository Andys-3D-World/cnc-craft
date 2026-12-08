/**
 * UPDATE-PRÜFUNG ÜBER GITHUB RELEASES
 *
 * Aktiv für das GitHub-Repository in UPDATE_REPO (gleich unter den Imports): Andys-3D-World/cnc-craft.
 * Das Repository muss öffentlich sein, sonst antwortet GitHub ohne Anmeldung mit „nicht gefunden“.
 * UPDATE_REPO leer setzen = Funktion aus (das Info-Fenster sagt dann „noch nicht aktiviert“).
 *
 * Ablauf:
 *   - Beim Start (höchstens einmal am Tag) oder per Knopf im Info-Fenster werden die
 *     Releases des Repositorys gelesen (GitHub-API, ohne Anmeldung, nur veröffentlichte –
 *     Entwürfe nicht). Beta-Versionen (Pre-Release) nur, wenn „Beta-Versionen anbieten“ an ist.
 *   - Ist eine neuere Version da, erscheint oben ein Knopf „⬆ v0.2.0“. Das Info-Fenster
 *     zeigt die Änderungen und lädt die passende Datei für dieses System herunter
 *     (Mac: .dmg passend zu Apple Silicon/Intel, Windows: -setup.exe, Linux: .AppImage).
 *     Der Download läuft im Browser; danach wie gewohnt installieren.
 *
 * Version und System kommen aus dem Rust-Teil (Befehl app_info, Version aus tauri.conf.json).
 * Prüfen, Vergleichen und Auswählen laufen in Rust (src-ui/updw.rs). Hier bleiben das Repository, die Einstellungen
 * und das letzte Ergebnis (das Info-Fenster liest sie).
 */
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { t } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";

/** GitHub-Repository "besitzer/name" – leer = Update-Funktion aus */
export const UPDATE_REPO = "Andys-3D-World/cnc-craft";

export interface AppInfo { version: string; os: string; arch: string }
export interface Asset { name: string; size: number; browser_download_url: string }
export interface Release { tag_name: string; name: string; body: string; html_url: string; draft: boolean; prerelease: boolean; published_at: string; assets: Asset[] }
export interface UpdateSettings { auto: boolean; betas: boolean; skip: string }
export interface UpdateResult { current: string; latest: Release | null; newer: boolean; asset: Asset | null }

export const updateSettings: UpdateSettings = { auto: true, betas: true, skip: "" };
export let lastResult: UpdateResult | null = null;
export const UPDATE_EVENT = "cnc-update-state";

const host = () => ({ invoke, openUrl, t, UPDATE_REPO, UPDATE_EVENT, updateSettings, setLast: (r: UpdateResult) => { lastResult = r; } });
const ui = () => rustUiNow();

/**
 * Repository, das tatsächlich benutzt wird. Zum Ausprobieren vor dem Aktivieren lässt es sich
 * in der Entwickler-Konsole setzen: localStorage.setItem("cnc_craft_update_repo_test", "besitzer/name")
 */
export function updateRepo(): string { return ui()?.upd_repo(host()) ?? UPDATE_REPO; }
export function saveSettings(s: Partial<UpdateSettings>) { ui()?.upd_save_settings(host(), s); }
export function updatesEnabled(repo = updateRepo()): boolean { return !!ui()?.upd_enabled(repo); }
export async function appInfo(): Promise<AppInfo> {
  const u = ui();
  return u ? await u.upd_app_info(host()) : { version: "0.0.0", os: "", arch: "" };
}
/** >0: a ist neuer als b ("v0.2.0-beta.3" < "0.2.0" < "0.2.1-beta") */
export function compareVersions(a: string, b: string): number { return ui()?.upd_compare(a, b) ?? 0; }
/** Passende Datei für dieses System */
export function pickAsset(assets: Asset[], os: string, arch: string): Asset | null { return ui()?.upd_pick_asset(assets, os, arch) ?? null; }
/** Releases lesen und das neueste passende heraussuchen */
export async function checkForUpdate(repo = updateRepo()): Promise<UpdateResult> {
  const u = ui();
  if (!u) throw new Error("no-rust-ui");
  return await u.upd_check(host(), repo);
}
export function errorText(e: unknown): string { return ui()?.upd_error_text(host(), e) ?? t("upd.err.net"); }
/** latest.json im Release = Update direkt aus der App möglich (signiert, update.rs) */
export function manifestAsset(r: UpdateResult): Asset | null { return ui()?.upd_manifest_asset(r) ?? null; }
/** Download im Browser starten (oder Release-Seite, wenn keine passende Datei dabei ist) */
export async function openDownload(r: UpdateResult) { await ui()?.upd_open_download(host(), r); }
/** Beim Start: einmal am Tag still prüfen */
export function initUpdater(log: (s: string) => void) { ui()?.upd_init(host(), log); }
