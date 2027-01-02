<div align="center">

# Minima Console

**A Windows 11 performance and system-optimization tool · Rust + WebView2 native window · Every change is reversible**

[![Version](https://img.shields.io/badge/version-0.1.18-3fb950?style=flat-square)](https://github.com/swszzs/Minima-control)
[![Platform](https://img.shields.io/badge/platform-Windows%2011%20x64-0078D4?style=flat-square&logo=windows11&logoColor=white)](https://github.com/swszzs/Minima-control)
[![Rust](https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white)](https://github.com/swszzs/Minima-control)
[![React](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black)](https://github.com/swszzs/Minima-control)
[![Vite](https://img.shields.io/badge/Vite-6-646CFF?style=flat-square&logo=vite&logoColor=white)](https://github.com/swszzs/Minima-control)
[![License](https://img.shields.io/badge/license-MIT-2ea44f?style=flat-square)](LICENSE)
[![Build](https://img.shields.io/github/actions/workflow/status/swszzs/Minima-control/build.yml?style=flat-square&label=build)](https://github.com/swszzs/Minima-control/actions/workflows/build.yml)

[简体中文](README.md) · **English**

[**Download**](https://github.com/swszzs/Minima-control/releases/latest) · [Features](#features) · [Quick start](#quick-start) · [Packaging & release](#packaging--release) · [FAQ](#faq)

</div>

> [!IMPORTANT]
> **Code signing**: Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).<br>
> Roles and signing scope: [Code signing policy](CODE_SIGNING_POLICY.en.md) ([中文](CODE_SIGNING_POLICY.md)); data handling: [Privacy policy](PRIVACY.en.md) ([中文](PRIVACY.md)); third-party components: [Third-party notices](THIRD_PARTY_NOTICES.en.md) ([中文](THIRD_PARTY_NOTICES.md)); license: [MIT License](LICENSE).

> Every tuning task that used to live across Task Manager, the registry, Group Policy and vendor control panels — live metrics, cleanup, background control, GPU tuning, network tweaks, update control — gathered into one native window, with a backup and restore record for every system write.

---

## Table of contents

- [Overview](#overview)
- [Features](#features)
- [Tech stack](#tech-stack)
- [Repository layout](#repository-layout)
- [Documentation](#documentation)
- [Requirements](#requirements)
- [Quick start](#quick-start)
- [Packaging & release](#packaging--release)
- [Data & configuration](#data--configuration)
- [Auto update](#auto-update)
- [Security design](#security-design)
- [Permissions, autostart and updates](#permissions-autostart-and-updates)
- [Third-party components](#third-party-components)
- [FAQ](#faq)
- [Version](#version)
- [Disclaimer](#disclaimer)
- [License & compliance](#license--compliance)

## Overview

Minima is a local Windows 11 tuning console. It runs entirely on the device and uploads nothing. The only two outbound requests are the update check and the game-rules sync — see the [Privacy policy](PRIVACY.en.md) for details.

Three principles run through the whole implementation:

| Principle | How it is enforced |
| :--- | :--- |
| **Reversible** | Every registry, service, power-scheme and startup-item modification is written to the `changes` table with `before` / `after` values, and can be reverted item by item or all at once |
| **Stays in bounds** | Built-in pages use a strict CSP, a navigation allow-list and IPC origin checks; system binaries are always invoked via absolute `System32` paths, with no temporary elevation scripts |
| **Out of the way** | Tray-resident with single-instance wake-up; game mode switches policies automatically and restores every process to its **original priority** on exit |

## Features

### Command center

| Page | Capabilities |
| :--- | :--- |
| **Dashboard** | System health score (startup items / services / privacy / performance), live CPU·GPU·memory·disk·network charts, scenario status and pending-restore reminders |
| **Performance** | Per-second metrics, per-process CPU / memory ranking, FPS and temperatures via PresentMon, desktop overlay (position / metrics / opacity configurable, adaptive to mixed-DPI multi-monitor setups) |
| **Game mode** | One-click switch: background processes to EcoQoS efficiency mode, background memory control (lower third-party background process memory priority and trim working sets — never suspends or kills processes, original memory priorities restored on exit), power plan to high performance, auto-maintenance paused, notifications silenced, foreground process elevated; detects games automatically and restores original priorities on exit |

### System tuning

| Page | Capabilities |
| :--- | :--- |
| **Startup** | Enumerates startup items, auto-start services and drivers, labels risk levels, toggles enable/disable |
| **Cleanup** | Statistically cleans temp files, update cache, crash dumps and more per category; protects against directory-junction escapes and reports deletion failures truthfully |
| **Debloat** | Uninstall / disable preinstalled UWP apps (critical components are rejected by an allow-deny list); 6 recommended privacy tweaks: telemetry, advertising ID, activity history, Start menu suggestions, lock-screen ads, Delivery Optimization P2P |
| **GPU** | Multi-adapter info, HAGS hardware-accelerated GPU scheduling (requires restart), vendor control-panel entry, per-app GPU preference, disable fullscreen optimizations (FSO) |
| **Memory** | Memory usage and commit, top processes, working-set trimming and standby-list purge, disk capacity overview |
| **Network** | Adapter status, measured latency / packet loss, one-click DNS presets (incl. IPv6), TCP stack tweaks (each labelled with risk and admin requirement) |
| **Windows Update** | Pauses Windows Update until 9999 with auto-renewal; Windows 10 / older Windows 11 also get a compatible policy; one-click resume restores the original settings |

### Console

| Page | Capabilities |
| :--- | :--- |
| **Software update** | Checks the update manifest, shows release notes, verifies SHA-256 and file size after download, runs a startup health probe after install and rolls back automatically if initialisation fails |
| **Settings & restore** | Module switches (disabled pages are hidden from navigation), start with Windows, start page, confirm-before-dangerous-action, auto update, auto-maintenance interval, rules & local data management, restore management for all changes |

## Tech stack

```text
Backend  Rust 2021
      ├─ wry + tao        drives the WebView2 window directly (no Tauri runtime)
      ├─ rusqlite         local SQLite (bundled, no external dependency)
      ├─ sysinfo          hardware and process metrics
      ├─ windows-sys      calls Win32 APIs directly (EcoQoS / services / registry / power)
      └─ include_dir      embeds the frontend build into the exe

Frontend  React 19 + TypeScript + Vite 6
      ├─ Minima Glyph     hand-drawn duotone line icon set (components/icons.tsx, no third-party icon library)
      └─ hand-written CSS no UI framework, zero runtime style dependencies

Packaging  embed-resource       elevation manifest + icon embedding
      scripts/package.ps1       self-extracting installer + update manifest
```

## Repository layout

> Convention: all paths are relative to the repository root; `path` — one-line responsibility, kept in sync with the module comments in the source.

```text
├─ src/                      Rust backend (23 modules)
│  ├─ main.rs                 Entry point: window, message loop, IPC routing, single instance
│  ├─ commands.rs             IPC command dispatch, event emission and health score
│  ├─ core.rs                 Config models (module switches / overlay / game policy) and capability probing
│  ├─ state.rs                Shared runtime state
│  ├─ events.rs               App event definitions and background event forwarding
│  ├─ metrics.rs              Performance metrics (CPU / memory / disk / network / temperature)
│  ├─ processes.rs            Process scanning, EcoQoS efficiency-mode and background memory-control handling
│  ├─ game.rs                 Game detection, game-mode switching and frame-time capture
│  ├─ overlay.rs              Desktop overlay window
│  ├─ gpu.rs                  GPU info, HAGS, FSO, GPU preference
│  ├─ memory.rs               Memory usage, working-set trimming and standby-list purge
│  ├─ network.rs              Adapters, DNS presets and TCP stack tuning
│  ├─ startup.rs              Startup items, services and drivers
│  ├─ cleanup.rs              Cleanup rules and safe deletion
│  ├─ debloat.rs              Preinstalled-app removal and privacy tweaks
│  ├─ winupdate.rs            Windows Update pause and resume
│  ├─ update.rs               Update check, verification and rollback
│  ├─ rules.rs                Rules loading, cloud sync and local cache
│  ├─ endpoints.rs            Built-in private endpoints (stored encoded, decoded at runtime; never shown in docs or UI)
│  ├─ db.rs                   Local SQLite: settings, change records, sessions, logs
│  ├─ tray.rs                 Tray icon and single-instance wake-up
│  ├─ winreg.rs               Registry read/write wrapper
│  └─ util.rs                 Path, registry, HTTP and elevation utilities
├─ ui/                        Frontend
│  ├─ index.html              Dev entry page
│  ├─ package.json            Frontend dependencies and scripts (dev / build)
│  ├─ tsconfig.json           TypeScript configuration
│  ├─ vite.config.ts          Vite config (outputs to ui/web, pre-compresses into ui/web-embed)
│  ├─ src/
│  │  ├─ main.tsx             React entry
│  │  ├─ App.tsx              Root component: navigation, page routing and global state
│  │  ├─ api.ts               IPC wrapper used by the frontend
│  │  ├─ ctx.ts               React context
│  │  ├─ format.ts            Formatting helpers
│  │  ├─ mock.ts              Mock backend for browser preview
│  │  ├─ types.ts             Shared frontend/backend types
│  │  ├─ styles.css           Global styles
│  │  ├─ components/          Shared components (Logo / icon set / charts / UI primitives; icons hand-drawn in icons.tsx)
│  │  └─ pages/               12 feature pages
│  ├─ web/                    Frontend build output for preview / debugging (generated by npm run build)
│  └─ web-embed/              Pre-compressed frontend assets (.z), embedded into the exe by include_dir (generated at build time)
├─ rules/                     Sample rules (apps.json / games.json / services.json; runtime rules are synced from the cloud)
├─ assets/                    minima.ico, PresentMon.exe, WebView2Loader.dll
├─ installer/
│  ├─ stub.rs                 Self-extracting installer stub
│  └─ uninstall.ps1           Uninstall script (removes autostart task, shortcuts, registry entries and user data)
├─ scripts/
│  ├─ package.ps1             Packaging script: builds UI and backend, produces installer and update manifest
│  ├─ release_notes.txt       Release notes (one item per line)
│  ├─ gen_icon.py             Generates the app icon assets/minima.ico
│  └─ theme_replace.py        UI palette replacement helper
├─ .github/workflows/
│  ├─ build.yml               CI: builds and verifies version metadata on push / PR
│  └─ release.yml             CI: on v* tags builds, submits for signing and publishes a Release
├─ .githooks/pre-commit       Pre-commit sensitive-data check (enable with: git config core.hooksPath .githooks)
├─ .gitignore                 Ignores target / dist / release / node_modules / logs / local databases
├─ build.rs                   Embeds elevation manifest, icon and version resource at compile time
├─ Cargo.toml / Cargo.lock    Rust dependencies and version definition
├─ LICENSE                    MIT license
├─ README.md / README.en.md   Project documentation (中文 / English)
├─ PRIVACY.md / .en.md        Privacy policy (中文 / English)
├─ CODE_SIGNING_POLICY.md / .en.md  Code signing policy (中文 / English)
└─ THIRD_PARTY_NOTICES.md / .en.md  Third-party notices (中文 / English)
```

## Documentation

Every document comes in two matching versions: Chinese (the default file) and English (`*.en.md`):

| Document | 中文 | English | Contents |
| :--- | :--- | :--- | :--- |
| Project docs | [README.md](README.md) | [README.en.md](README.en.md) | Features, build, packaging and permissions |
| Privacy policy | [PRIVACY.md](PRIVACY.md) | [PRIVACY.en.md](PRIVACY.en.md) | Outbound requests and local data |
| Code signing policy | [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) | [CODE_SIGNING_POLICY.en.md](CODE_SIGNING_POLICY.en.md) | Signing scope, roles and verification |
| Third-party notices | [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | [THIRD_PARTY_NOTICES.en.md](THIRD_PARTY_NOTICES.en.md) | Third-party components, versions and licenses |
| License | [LICENSE](LICENSE) | — | MIT license |

## Requirements

| Dependency | Version / notes |
| :--- | :--- |
| Windows 11 x64 | Target OS (Windows 10 is not supported) |
| Rust | stable toolchain, GNU or MSVC |
| MinGW-w64 | GNU toolchain needs `gcc.exe`; the script probes `~/.tools/mingw64`, `C:\msys64\mingw64` and similar locations |
| Node.js | 18 or later, for building the frontend |
| WebView2 Runtime | Usually preinstalled on Windows 11 |

## Quick start

```powershell
# 1. Frontend dependencies
cd ui
npm install
npm run dev          # http://127.0.0.1:5183 — preview the UI in a browser with mock data

# 2. Backend (elevated terminal; the build writes registry keys and WebView2 resources)
cd ..
cargo build
cargo run
```

> [!IMPORTANT]
> `npm run build` in `ui` runs `tsc --noEmit` first, then `vite build` into `ui/web`, and pre-compresses the output into `ui/web-embed`; the Rust side embeds the compressed assets via `include_dir` and inflates them per request. **After changing the frontend you must run `cargo build` again** — refreshing the window alone will not show changes.

## Packaging & release

```powershell
# Full flow: build UI → build Rust → build installer → build update manifest
powershell -ExecutionPolicy Bypass -File scripts\package.ps1

# Specify version and package URL prefix (the prefix is kept privately by the maintainer and never written to the repo)
powershell -ExecutionPolicy Bypass -File scripts\package.ps1 `
  -Version 0.1.18 `
  -VersionCode 20322 `
  -PkgUrlBase <package-url-prefix>

# Re-package only, reusing existing build output
powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -SkipBuild
```

Outputs go to `dist/` (ignored by `.gitignore`):

| File | Purpose |
| :--- | :--- |
| `Minima_<version>.exe` | Update package downloaded by the client |
| `MinimaSetup.exe` | Self-extracting installer (stub + payload + `MINIMAPKG1` footer) |
| `latest.json` | Update manifest: `version`, `version_code`, `pkg_url`, `sha256`, `size`, `release_time`, `notes` |

Official builds are distributed only through [GitHub Releases](https://github.com/swszzs/Minima-control/releases); no `dist` output is committed to the repository. Distributed files:

| File | Description |
| :--- | :--- |
| `MinimaSetup.exe` | Installer (self-extracting, ships the uninstall script) |
| `Minima_<version>.exe` | Main program and the download target of auto update (must sit next to `WebView2Loader.dll` at runtime) |
| `latest.json` | Update manifest read by the client at startup |
| `SHA256SUMS.txt` | SHA-256 checksums of the files above |

Verify hash and signature before installing or upgrading:

```powershell
Get-FileHash .\Minima_0.1.18.exe -Algorithm SHA256
Get-AuthenticodeSignature .\Minima_0.1.18.exe | Format-List Status, SignerCertificate
```

Builds are produced by CI from this repository and submitted to [SignPath](https://signpath.org/) for manual per-version approval; builds that are not signed are not released. See the [Code signing policy](CODE_SIGNING_POLICY.en.md).

## Data & configuration

| Path | Contents |
| :--- | :--- |
| `%LOCALAPPDATA%\Minima\` | Local SQLite (settings, change records, game sessions, logs) |
| `%LOCALAPPDATA%\Minima\rules\` | `game.json` / `apps.json` / `services.json`, downloaded from the cloud on first launch; managed under "Settings & restore → Rules & local data" |

When upgrading from an older version, if `Minima\` does not exist yet the contents of `%LOCALAPPDATA%\NexusControl\` are copied over automatically.

## Auto update

```text
Startup
 └─ Silently fetch the update manifest (HTTPS, same host)
     └─ version_code > local APP_VERSION_CODE ? update available
         ├─ Download package → verify size + SHA-256 → install
         └─ Startup health probe after restart → roll back to the previous version if the UI fails to initialise
```

- Versions are compared by a dedicated `version_code`, decoupled from the semantic version
- The manifest URL and checksums are read by the backend only; **URLs or hashes passed from the UI are rejected**
- Packages are downloaded and installed automatically only when the user explicitly enables "automatic updates"; otherwise the UI just shows a notice

## Security design

| Area | Measure |
| :--- | :--- |
| Privileges | `requireAdministrator` manifest by default; `MINIMA_TEST_NO_MANIFEST=1` temporarily downgrades to `asInvoker` for tests only. Why elevation is needed, the autostart task and how to turn it off: see [Permissions, autostart and updates](#permissions-autostart-and-updates) |
| UI | Strict CSP, navigation allow-list, IPC origin checks; no remote content is loaded |
| System calls | Always use absolute `System32` paths; no temporary elevation scripts are written to disk |
| Data | Everything is stored in local SQLite, nothing is uploaded; only the update check and game-rules sync leave the device |
| Endpoints | Update, rules-sync and download URLs are stored encoded in `src/endpoints.rs` and never appear in plain text in source comments, docs, UI or logs |

## Permissions, autostart and updates

This section lists **everything** the program does with elevated privileges, including defaults and how to turn it off. There is no hidden behaviour: apart from the table below, Minima creates no services, installs no background drivers and ships nothing beyond the installer and its uninstaller.

### Why administrator rights are needed

Minima modifies **machine-wide** settings that a standard user cannot write:

| Operation | Elevated target |
| :--- | :--- |
| Power plans, core parking, processor performance | `HKLM\SYSTEM\CurrentControlSet\Control\Power` |
| Startup items, service start/stop and start type | `HKLM\SYSTEM\CurrentControlSet\Services`, Task Scheduler library |
| Preinstalled app removal, cleanup scope checks | System component directories and the `HKLM` software hive |
| Network parameters (TCP globals, DNS) | `HKLM\SYSTEM\CurrentControlSet\Services\Tcpip` |
| GPU-related registry keys | `HKLM\SYSTEM\CurrentControlSet\Control\Class` |
| Windows Update pause | `HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings`, `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU` |

The executable manifest therefore declares `requireAdministrator`, so **every first launch from Explorer or the installer shows a UAC prompt**; declining it means the program does not run.

### Behaviour list (with defaults)

| Behaviour | Trigger | Default | How to turn it off / undo |
| :--- | :--- | :--- | :--- |
| UAC elevation prompt | every manual launch | always | cannot be disabled (required to work) |
| Logon autostart: scheduled task `Minima` (`RunLevel=Highest`, `LogonType=Interactive`) | user logon | **ON** | turn off "Start with Windows" in Settings (the task is deleted), or delete the `Minima` task in Task Scheduler |
| Silent highest-privilege launch (consequence of the task above, **no UAC prompt**) | the task above | tied to autostart | turning autostart off removes it |
| Update check (`HTTPS GET`, one fixed URL) | after startup | ON (checks and notifies only, no auto install) | stay offline to avoid the request; auto download/install is OFF by default and can be enabled on the "Software update" page |
| Game-rules sync (`HTTPS GET`, one built-in fixed URL) | after startup and every 6 hours | ON (overwrites built-in rules only when the cloud `version` is newer, custom rules are kept) | stay offline to avoid the request; or click "Check for rule updates" manually under "Settings & restore → Rules" |
| Downloading an update and replacing its own binary | user clicks "Install", or user enables "automatic updates" | **OFF** (notify only) | leave it off; installation always requires confirmation |
| Extract and run `PresentMon.exe` for frame-time capture | opening the game page and starting capture | on demand | stop capture; the file lives in `%LOCALAPPDATA%\Minima\tools\` and can be deleted |
| Modify system settings | user clicks a specific tweak | — | confirmation dialog per action; all changes are recorded in the `changes` table and can be reverted item by item or all at once |

> [!NOTE]
> On "no hidden behaviour": the autostart task that launches silently with highest privileges is the most important item to be transparent about in Minima's permission model. If you do not need start-at-logon, turn off "Start with Windows" in Settings — the task is deleted without leftovers.

### How update packages are verified

Update verification consists of four checks, run in order; failing any one aborts the update:

1. **Manifest over HTTPS**: a built-in private fixed URL (stored encoded in the backend, never in plain text in source, docs or UI), transferred over TLS; **URLs passed from the UI or the manifest are rejected**
2. **Field allow-list**: `version` / `version_code` / `pkg_url` must exist; `sha256` must be 64 hex digits; `size` must be within 1 B – 256 MB
3. **Same-host rule**: the package host must match the manifest host exactly; a manifest pointing at an external host such as `example.com` is rejected
4. **Integrity check**: after download the byte length and SHA-256 are compared; any mismatch aborts and nothing is executed

Replacement is reversible too: the old binary is backed up as `Minima.exe.bak`, the new version must write a health probe or the updater rolls back, and `%LOCALAPPDATA%\Minima\updates\` is cleaned after success. The PowerShell logic runs as an in-memory `EncodedCommand`; no `.ps1` script file is dropped to disk.

**Honest limitation**: verification currently is "TLS + same host + size + SHA-256" — **no Authenticode verification yet**, and the manifest itself is not signed. That means the trust anchors today are your device and the built-in update service domain. Once SignPath signing is available, the updater will additionally require the package signer to be the expected SignPath Foundation subject, and this section will be updated accordingly.

## Third-party components

| Component | Purpose | Notes |
| :--- | :--- | :--- |
| `assets/PresentMon.exe` | Frame rate and present-latency capture | Intel PresentMon 2.6.1, MIT |
| `assets/WebView2Loader.dll` | WebView2 loader | Microsoft redistributable (Microsoft WebView2 SDK) |

The full list of versions, licenses and distribution methods (including Rust / npm dependencies) is in the [Third-party notices](THIRD_PARTY_NOTICES.en.md). The upstream binaries above are outside the signing scope of this project.

## FAQ

<details>
<summary><b>Build fails at link time / GNU linker errors</b></summary>

With a non-ASCII or space-containing project path the GNU linker may fail. The packaging script points `CARGO_TARGET_DIR` at a pure-ASCII path; set the same for manual builds:

```powershell
$env:CARGO_TARGET_DIR = "$env:USERPROFILE\.cache\minima-target"
```
</details>

<details>
<summary><b>“WebView2Loader.dll is missing” on launch</b></summary>

It lives in `assets/` and is extracted next to the exe during installation. Copying `Minima.exe` elsewhere alone will fail to start.
</details>

<details>
<summary><b>The minimum window is 1180×740 and does not fit small screens</b></summary>

The window computes its initial size dynamically from the primary screen size and DPI and centres itself; 1366×768 and high-scaling environments work as well — 1180×740 is only a lower bound.
</details>

<details>
<summary><b>Clicking close leaves the process running</b></summary>

The close button hides to the tray. To really exit, use "Exit Minima" in the tray menu, or turn off "Start with Windows" in "Settings & restore" and reboot.
</details>

<details>
<summary><b>I changed the frontend but the client looks the same</b></summary>

The frontend build is embedded into `Minima.exe`; you need to run `cargo build` again (or run `scripts\package.ps1`) for changes to appear.
</details>

## Version

| Item | Value |
| :--- | :--- |
| App version | `0.1.18` |
| Version code | `20322` |
| Minimum OS | Windows 11 x64 |

## Disclaimer

This tool modifies system registry keys, services, power schemes and network configuration. All changes keep a restore record, but you should still create a system restore point before use and validate in a non-production environment first. Any system malfunction or data loss caused by using this tool is the user's own responsibility.

## License & compliance

| Document | Contents |
| :--- | :--- |
| [LICENSE](LICENSE) | MIT license |
| [PRIVACY.en.md](PRIVACY.en.md) | Privacy policy: outbound requests are the update check and game-rules sync only |
| [CODE_SIGNING_POLICY.en.md](CODE_SIGNING_POLICY.en.md) | Code signing policy, team roles, artifact verification |
| [THIRD_PARTY_NOTICES.en.md](THIRD_PARTY_NOTICES.en.md) | Third-party components and licenses |

Uninstall: prefer "Installed apps" in Windows (it runs `uninstall.ps1` from the program directory, removing the autostart task, shortcuts, uninstall registry entry and user data). If you delete the install directory manually, also remove the `Minima` scheduled task and `%LOCALAPPDATA%\Minima`.