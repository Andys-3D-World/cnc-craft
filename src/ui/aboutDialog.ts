/**
 * INFO & UPDATES (Knopf ⓘ oben rechts)
 *
 *   - Version, System, Hinweis „Beta“
 *   - Update-Prüfung über GitHub Releases (update/updater.ts):
 *       „Jetzt nach Updates suchen“, automatisch beim Start (einmal am Tag), Beta-Versionen anbieten
 *       neue Version: Änderungen, Download der passenden Datei, Release-Seite, „Überspringen“
 *   - Solange kein Repository eingetragen ist: „Update-Funktion noch nicht aktiviert“
 * Gibt es ein Update, erscheint oben zusätzlich der Knopf „⬆ v…“ (öffnet dieses Fenster).
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { openUrl } from "@tauri-apps/plugin-opener";
import { settingsDir } from "../settingsStore";
import {
  updateRepo, UPDATE_EVENT, updateSettings, saveSettings, updatesEnabled, appInfo, checkForUpdate,
  openDownload, errorText, lastResult, UpdateResult, manifestAsset
} from "../update/updater";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { machine } from "../machine";
import { openBugReportDialog } from "./bugReportDialog";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}
const mb = (n: number) => (n / 1048576).toFixed(1).replace(".", ",") + " MB";
const osName = (os: string, arch: string) =>
  (os === "macos" ? "macOS" : os === "windows" ? "Windows" : os === "linux" ? "Linux" : os || "?") + (arch ? ` (${arch === "aarch64" ? "ARM / Apple Silicon" : arch})` : "");

function showPill(r: UpdateResult | null) {
  const pill = document.getElementById("update-pill");
  if (!pill) return;
  const show = !!r && r.newer && !!r.latest && r.latest.tag_name !== updateSettings.skip;
  pill.style.display = show ? "" : "none";
  if (show) {
    pill.textContent = `⬆ ${r!.latest!.tag_name}`;
    pill.setAttribute("data-tip", t("upd.pillTip", { v: r!.latest!.tag_name }));
  }
}

/** Freiwillige Unterstützung (Ko-fi) */
export const SUPPORT_URL = "https://ko-fi.com/andys3dworld";

export function initAboutDialog(log: (s: string) => void) {
  document.getElementById("about-btn")?.addEventListener("click", () => openAboutDialog(log));
  document.getElementById("update-pill")?.addEventListener("click", () => openAboutDialog(log));
  window.addEventListener(UPDATE_EVENT, (e) => showPill((e as CustomEvent).detail));
  window.addEventListener("cnc-language-changed", () => showPill(lastResult));
}

/** Karte einer neuen Version (Daten für beide Fenster) */
type Card = { title: string; beta: boolean; date: string; body: string; manifest: boolean; asset: { name: string; size: string } | null; after: string };
/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster eine Meldung an Rust */
type AOut = {
  status(text: string): void;
  card(c: Card | null): void;
  checkOff(off: boolean): void;
  prog(show: boolean, text: string): void;
  instOff(off: boolean): void;
  after(show: boolean, text: string): void;
  lic(show: boolean, text: string, top?: boolean): void;
  remove(): void;
};

/** Updates suchen und zeigen, Lizenzen, Knöpfe – für beide Fenster gleich */
function aboutCtl(log: (s: string) => void, out: AOut) {
  let cur: UpdateResult | null = null;
  const show = (r: UpdateResult) => {
    cur = null;
    if (!r.latest) { out.status(t("upd.noReleases")); out.card(null); return; }
    if (!r.newer) { out.status(t("upd.upToDate", { v: r.current })); out.card(null); return; }
    const rel = r.latest;
    cur = r;
    out.status(t("upd.available", { v: rel.tag_name, cur: r.current }));
    out.card({ title: rel.name || rel.tag_name, beta: !!rel.prerelease, date: rel.published_at ? new Date(rel.published_at).toLocaleDateString() : "",
      body: rel.body ? rel.body.slice(0, 4000) : "", manifest: !!manifestAsset(r), asset: r.asset ? { name: r.asset.name, size: mb(r.asset.size) } : null,
      after: t("upd.after." + (r.asset ? "dl" : "page")) });
  };
  async function run() {
    out.checkOff(true);
    out.status(t("upd.checking"));
    out.card(null);
    cur = null;
    try {
      const r = await checkForUpdate();
      // „Überspringen“ gilt nur für die automatische Prüfung – von Hand gesucht wird alles gezeigt
      show(r);
    } catch (e) {
      out.status(errorText(e));
    } finally {
      out.checkOff(false);
    }
  }
  const close = () => out.remove();
  return {
    start(on: boolean) { if (!on) return; if (lastResult) show(lastResult); else void run(); },
    close,
    check: () => void run(),
    bug: () => { close(); void openBugReportDialog(log); },
    kofi: async () => { try { await openUrl(SUPPORT_URL); } catch { window.open(SUPPORT_URL, "_blank"); } },
    // Lizenztexte liegen in public/licenses/ (tools/licenses/generate.py) und kommen mit der App mit
    lic: async (file: string) => {
      out.lic(true, "…");
      try {
        const r = await fetch(`/licenses/${file}`);
        if (!r.ok) throw new Error(String(r.status));
        out.lic(true, await r.text(), true);
      } catch {
        out.lic(true, t("about.licError"));
      }
    },
    auto: (on: boolean) => saveSettings({ auto: on }),
    betas: (on: boolean) => { saveSettings({ betas: on }); void run(); },
    repo: () => { openDownload({ current: "", newer: false, asset: null, latest: { html_url: `https://github.com/${updateRepo()}/releases` } as any }); },
    // Update direkt aus der App: laden, Unterschrift prüfen, installieren, neu starten (update.rs)
    install: async () => {
      const r = cur, manifest = r && manifestAsset(r);
      if (!r || !manifest) return;
      if (machine.job.active) { out.prog(true, t("upd.jobRunning")); return; }
      out.instOff(true);
      out.prog(true, t("upd.installing"));
      const off = await listen<{ done: number; total: number | null }>("update-progress", e => {
        const { done, total } = e.payload;
        out.prog(true, t("upd.installing") + " " + (total ? Math.round(done / total * 100) + " %" : mb(done)));
      });
      try {
        // kept = Name der Kopie der bisherigen Version (nur Linux-AppImage, sonst leer)
        const res = await invoke<{ version: string; kept: string }>("update_install", { manifest: manifest.browser_download_url });
        const v = res.version;
        if (!v) { out.prog(true, t("upd.upToDate", { v: r.current })); return; }
        log(t("upd.log.installed", { v }));
        const kept = res.kept ? t("upd.keptOld", { f: res.kept }) : "";
        if (kept) log(kept);
        out.prog(true, t("upd.restarting") + (kept ? " " + kept : ""));
        // mit Kopie etwas länger warten, damit man den Dateinamen lesen kann
        setTimeout(() => { void invoke("update_restart"); }, kept ? 5000 : 1200);
      } catch (e) {
        const m = String(e);
        out.prog(true, m.startsWith("keep-copy:")
          ? t("upd.keepErr", { e: m.slice("keep-copy:".length).trim() })
          : t("upd.installErr", { e: m }));
        out.instOff(false);
      } finally {
        off();
      }
    },
    dl: async () => {
      const r = cur;
      if (!r) return;
      await openDownload(r);
      out.after(true, t("upd.after.dl"));
      log(t("upd.log.download", { f: r.asset!.name }));
    },
    page: async () => { if (cur) await openDownload({ ...cur, asset: null }); },
    skip: () => {
      const r = cur;
      if (!r?.latest) return;
      saveSettings({ skip: r.latest.tag_name });
      showPill(r);
      out.status(t("upd.skipped", { v: r.latest.tag_name }));
      out.card(null);
      cur = null;
    },
  };
}

export async function openAboutDialog(log: (s: string) => void) {
  const ui = options.rust2d ? await loadRustUi() : null;
  if (ui?.open_about && options.rust2d) return openAboutRust(ui, log);
  return openAboutTs(log);
}

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet, Suchen, Laden und Installieren bleiben hier */
async function openAboutRust(ui: any, log: (s: string) => void) {
  document.getElementById("about-dialog-overlay")?.remove();
  const me = await appInfo();
  const on = updatesEnabled();
  let cb: ((json: string) => void) | null = null;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  const ctl = aboutCtl(log, {
    status: text => tell({ status: text }),
    card: c => tell({ card: c }),
    checkOff: off => tell({ checkOff: off }),
    prog: (show, text) => tell({ prog: { show, text } }),
    instOff: off => tell({ instOff: off }),
    after: (show, text) => tell({ after: { show, text } }),
    lic: (show, text, top) => {
      tell({ lic: { show, text } });
      if (top) setTimeout(() => { const l = document.getElementById("about-lic"); if (l) l.scrollTop = 0; });
    },
    remove: () => ui.close_about(),
  });
  const texts = Object.fromEntries([...keysWithPrefix("upd."), ...keysWithPrefix("about."), "bug.aboutTitle", "bug.aboutText", "bug.title", "store.title"].map(k => [k, t(k)]));
  const dir = settingsDir();
  ui.open_about(JSON.stringify(texts), JSON.stringify({ ver: t("upd.version", { v: me.version }), os: osName(me.os, me.arch), on, auto: updateSettings.auto, betas: updateSettings.betas,
    repo: updateRepo(), dir: dir || "", store: t(dir ? "store.info" : "store.noFile") }), {
    bind: (f: (json: string) => void) => { cb = f; },
    start: () => ctl.start(on),
    close: ctl.close, check: ctl.check, bug: ctl.bug, kofi: () => void ctl.kofi(), lic: (f: string) => void ctl.lic(f),
    auto: ctl.auto, betas: ctl.betas, repo: ctl.repo, install: () => void ctl.install(), dl: () => void ctl.dl(), page: () => void ctl.page(), skip: ctl.skip,
  });
}

/** Karte im bisherigen Fenster */
function cardHtml(c: Card): string {
  return `
      <div class="upd-card">
        <div class="upd-title"><b>${esc(c.title)}</b>${c.beta ? ` <span class="about-beta">Beta</span>` : ""}<span>${esc(c.date)}</span></div>
        ${c.body ? `<pre class="upd-notes">${esc(c.body)}</pre>` : ""}
        ${c.manifest ? `<button id="upd-install" class="btn-primary">⟳ ${esc(t("upd.install"))}</button>
          <div id="upd-progress" class="about-status" style="display:none;"></div>` : ""}
        ${c.asset
          ? `<button id="upd-dl" class="${c.manifest ? "btn-secondary" : "btn-primary"}">⬇ ${esc(t("upd.download"))} <small>${esc(c.asset.name)} · ${c.asset.size}</small></button>`
          : `<div class="about-status">${esc(t("upd.noAsset"))}</div>`}
        <div class="upd-btns">
          <button id="upd-page" class="btn-secondary">🌐 ${esc(t("upd.page"))}</button>
          <button id="upd-skip" class="btn-secondary">${esc(t("upd.skip"))}</button>
        </div>
        <div id="upd-after" class="about-status" style="display:none;">${esc(c.after)}</div>
      </div>`;
}

async function openAboutTs(log: (s: string) => void) {
  document.getElementById("about-dialog-overlay")?.remove();
  const me = await appInfo();
  const on = updatesEnabled();
  const ov = document.createElement("div");
  ov.id = "about-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box about-box" role="dialog">
      <div class="about-head">
        <div class="about-logo">🛠️</div>
        <div>
          <h3>CNC Craft</h3>
          <div class="about-ver">${esc(t("upd.version", { v: me.version }))} <span class="about-beta">Beta</span></div>
          <div class="about-sys">${esc(osName(me.os, me.arch))}</div>
          <div class="about-sys">${esc(t("about.license"))}</div>
          <div class="about-sys">© 2026 Andys 3D World · ${esc(t("about.noWarranty"))}</div>
        </div>
      </div>
      <div class="about-section">
        <h4>⬆ ${esc(t("upd.title"))}</h4>
        ${on ? `
          <label class="about-check"><input type="checkbox" id="upd-auto" ${updateSettings.auto ? "checked" : ""}> ${esc(t("upd.auto"))}</label>
          <label class="about-check"><input type="checkbox" id="upd-betas" ${updateSettings.betas ? "checked" : ""}> ${esc(t("upd.betas"))}</label>
          <button id="upd-check" class="btn-primary">🔍 ${esc(t("upd.check"))}</button>
          <div id="upd-status" class="about-status"></div>
          <div id="upd-result"></div>
          <div class="about-repo">GitHub: <a href="#" id="upd-repo">${esc(updateRepo())}</a></div>
          <div class="about-status">🔒 ${esc(t("about.privacy"))}</div>
        ` : `<div class="about-status">${esc(t("upd.disabled"))}</div>`}
      </div>
      <div class="about-section">
        <h4>🐞 ${esc(t("bug.aboutTitle"))}</h4>
        <div class="about-status">${esc(t("bug.aboutText"))}</div>
        <button id="about-bug" class="btn-secondary">🐞 ${esc(t("bug.title"))}</button>
      </div>
      <div class="about-section about-support">
        <h4>❤️ ${esc(t("about.support"))}</h4>
        <div class="about-status">${esc(t("about.supportText"))}</div>
        <button id="about-kofi" class="btn-secondary">☕ ${esc(t("about.supportBtn"))}</button>
      </div>
      <div class="about-section">
        <h4>📜 ${esc(t("about.licTitle"))}</h4>
        <div class="about-status">${esc(t("about.licText"))}</div>
        <div class="upd-btns">
          <button class="btn-secondary" data-lic="LICENSE.txt">${esc(t("about.licGpl"))}</button>
          <button class="btn-secondary" data-lic="THIRD_PARTY_NOTICES.md">${esc(t("about.licNotices"))}</button>
          <button class="btn-secondary" data-lic="THIRD_PARTY_LICENSES.txt">${esc(t("about.licLibs"))}</button>
        </div>
        <pre id="about-lic" class="upd-notes about-lic" style="display:none;"></pre>
      </div>
      <div class="about-section">
        <h4>💾 ${esc(t("store.title"))}</h4>
        <div class="about-status">${esc(t(settingsDir() ? "store.info" : "store.noFile"))}</div>
        ${settingsDir() ? `<div class="about-path" title="${esc(settingsDir())}">${esc(settingsDir())}</div>` : ""}
      </div>
      <div class="dlg-buttons"><button id="about-close" class="btn-secondary" style="flex:1;">${esc(t("upd.close"))}</button></div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement>(sel: string) => ov.querySelector(sel) as E | null;
  const box = $<HTMLElement>("#upd-result");
  const ctl = aboutCtl(log, {
    status: text => { const e = $<HTMLElement>("#upd-status"); if (e) e.textContent = text; },
    card: c => {
      if (!box) return;
      box.innerHTML = c ? cardHtml(c) : "";
      if (!c) return;
      const inst = box.querySelector<HTMLButtonElement>("#upd-install");
      if (inst) inst.onclick = () => void ctl.install();
      box.querySelector<HTMLButtonElement>("#upd-dl")?.addEventListener("click", () => void ctl.dl());
      box.querySelector<HTMLButtonElement>("#upd-page")!.onclick = () => void ctl.page();
      box.querySelector<HTMLButtonElement>("#upd-skip")!.onclick = ctl.skip;
    },
    checkOff: off => { const b = $<HTMLButtonElement>("#upd-check"); if (b) b.disabled = off; },
    prog: (show, text) => { const e = $<HTMLElement>("#upd-progress"); if (!e) return; e.textContent = text; e.style.display = show ? "" : "none"; },
    instOff: off => { const b = $<HTMLButtonElement>("#upd-install"); if (b) b.disabled = off; },
    after: (show, text) => { const e = $<HTMLElement>("#upd-after"); if (!e) return; e.textContent = text; e.style.display = show ? "" : "none"; },
    lic: (show, text, top) => { const e = $<HTMLElement>("#about-lic"); if (!e) return; e.style.display = show ? "" : "none"; e.textContent = text; if (top) e.scrollTop = 0; },
    remove: () => ov.remove(),
  });
  ov.addEventListener("mousedown", e => { if (e.target === ov) ctl.close(); });
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") ctl.close(); });
  $<HTMLButtonElement>("#about-close")!.onclick = ctl.close;
  $<HTMLButtonElement>("#about-bug")!.onclick = ctl.bug;
  $<HTMLButtonElement>("#about-kofi")!.onclick = () => void ctl.kofi();
  ov.querySelectorAll<HTMLButtonElement>("[data-lic]").forEach(b => b.onclick = () => void ctl.lic(b.dataset.lic!));
  if (on) {
    $<HTMLInputElement>("#upd-auto")!.onchange = (e) => ctl.auto((e.target as HTMLInputElement).checked);
    $<HTMLInputElement>("#upd-betas")!.onchange = (e) => ctl.betas((e.target as HTMLInputElement).checked);
    $<HTMLElement>("#upd-repo")!.onclick = (e) => { e.preventDefault(); ctl.repo(); };
    $<HTMLButtonElement>("#upd-check")!.onclick = ctl.check;
  }
  ctl.start(on);
}
