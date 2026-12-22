# CNC Craft as a Flatpak

Our own package with its own package source on the website. It is made from the `.deb` of the release, so it contains exactly the same program.
This recipe is **not** meant for Flathub: their rules do not allow recipes written with the help of an AI.

| File | What it does |
|---|---|
| `io.github.andys_3d_world.cnc-craft.yml` | recipe and permissions |
| `cnc-craft.sh` | start script: settings in the same place as AppImage and .deb |
| `…desktop`, `metainfo.xml.in` | menu entry and description for the software app |
| `tools/flatpak/build.sh`, `check.sh` | build; install and start it on a computer without a screen |
| `.github/workflows/flatpak.yml` | both of them on GitHub, by hand or from `native-build.yml` / `native-release.yml` |
| `.github/workflows/pages.yml` | publishes the website together with the package source |

## Switched on since 22 December 2026

- Signing key: Ed25519, only for this package, fingerprint `F09F90C13B51341D2BD6F0EEF47A9309FB434BA8`. The private part is the secret
  `FLATPAK_GPG_KEY` (base64) and needs a safe backup. If it is lost, installed copies no longer accept updates.
- Settings → Pages → Source is "GitHub Actions": `pages.yml` publishes the website on every change in `docs/` and after every release.
- The variable `FLATPAK` = `on` (Settings → Secrets and variables → Actions → Variables). Any other value makes releases without a Flatpak;
  the website then needs the source "Deploy from a branch", `main`, `/docs`.
- To check the key: run the workflow "Flatpak" by hand with "sign". It publishes nothing.

The next release is the first one with a Flatpak. The button on the website shows up by itself; add the section below to the READMEs.

## Text for the README (once a release has it)

> **Flatpak (one click, updates by itself):** open <https://andys-3d-world.github.io/cnc-craft/flatpak/cnc-craft.flatpakref> with the software app, or in a terminal:
> `flatpak install --user https://andys-3d-world.github.io/cnc-craft/flatpak/cnc-craft.flatpakref`
> The USB connection needs the group "dialout" / "uucp" here too.

## Not tried yet

USB connection to a real machine, camera, file dialogs and gamepad on a real Linux desktop.
