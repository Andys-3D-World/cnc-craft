/**
 * STARTSEITE: zuletzt benutzte Projekte mit Bild. Beim Start nur, wenn es welche gibt, die Zeichnung leer ist und es nicht
 * abgeschaltet wurde. Über „Datei → Zuletzt benutzt“ jederzeit.
 */
import { t, currentLanguage } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { state } from "../main";
import { openProjectPath, openProjectWithDialog } from "../importers/importManager";
import { isDirty } from "../editor/projectDirty";
import { RecentItem, recentAllow, recentList, recentRemove } from "../recent";

const KEY = "cnc_craft_start_page";
const enabled = () => { try { return localStorage.getItem(KEY) !== "0"; } catch { return true; } };

export async function openStartPage(atStart: boolean, items?: RecentItem[]): Promise<void> {
  if (atStart && (!enabled() || state.shapes.length || isDirty())) return;
  const list = items ?? await recentList();
  // die Seite zeichnet Rust (src-ui/menuw.rs); Öffnen, Prüfen und Entfernen bleiben hier
  const ui = (await loadRustUi())!;
  if (atStart && (!list.length || state.shapes.length || document.querySelector(".dlg-overlay"))) return;
  document.getElementById("start-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "start-overlay";
  ov.className = "dlg-overlay";
  const setOn = (on: boolean) => { try { localStorage.setItem(KEY, on ? "1" : "0"); } catch { /* egal */ } };
  const dateOf = (r: RecentItem) => r.exists ? new Date(r.used * 1000).toLocaleString(currentLanguage(), { dateStyle: "medium", timeStyle: "short" }) : t("start.gone");
  const thumbOk = (r: RecentItem) => /^data:image\/(jpeg|png);base64,[A-Za-z0-9+/=]+$/.test(r.thumb);
  const close = () => ov.remove();
  const fill = (l: RecentItem[]) => {
    ui.mount_start_page(ov, JSON.stringify({
      title: t("start.title"), newText: t(atStart ? "start.new" : "dlg.close"), open: t("start.open"), atStart: t("start.atStart"),
      remove: t("start.remove"), empty: t("start.empty"), on: enabled(),
      cards: l.map(r => ({ name: r.name, sub: dateOf(r), folder: r.folder, path: r.path, exists: r.exists, thumb: thumbOk(r) ? r.thumb : "" })),
    }), {
      newClick: close,
      openDlg: () => { close(); void openProjectWithDialog(); },
      toggle: (on: boolean) => setOn(on),
      open: async (i: number) => {
        const r = l[i], card = ov.querySelectorAll<HTMLElement>(".start-card")[i];
        if (!r) return;
        if (!await recentAllow(r.path)) { const sub = card?.querySelector(".start-open span"); if (sub) sub.textContent = t("start.gone"); card?.classList.add("gone"); return; }
        close();
        await openProjectPath(r.path);
      },
      del: async (i: number) => { const r = l[i]; if (!r) return; await recentRemove(r.path); fill(await recentList()); },
    });
  };
  fill(list);
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  document.body.appendChild(ov);
  (ov.querySelector(".start-open:not(:disabled)") as HTMLElement | null ?? ov.querySelector('[data-act="new"]') as HTMLElement).focus();
}
