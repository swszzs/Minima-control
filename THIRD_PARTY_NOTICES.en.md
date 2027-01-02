# Third-Party Notices

[简体中文](THIRD_PARTY_NOTICES.md) · **English**

This project's own code is released under the [MIT](LICENSE) license. Release packages also contain the following third-party components, whose copyrights belong to their respective authors and which are governed by their own license terms.

| Component | Version | Purpose | License | Distribution |
| --- | --- | --- | --- | --- |
| [PresentMon](https://github.com/GameTechDev/PresentMon) (`assets/PresentMon.exe`) | 2.6.1 (Intel) | Frame rate and present-latency capture | MIT | Embedded into `Minima.exe` at compile time via `include_bytes!`, extracted to `%LOCALAPPDATA%\Minima\tools\` at runtime and invoked |
| `assets/WebView2Loader.dll` | Microsoft WebView2 SDK | Loads the WebView2 runtime to render the UI | Microsoft redistributable terms | Extracted to the program directory by the installer |
| WebView2 Runtime | System component | Chromium-based rendering | Microsoft terms | Uses the runtime already installed on the system; not redistributed |

## Rust / npm dependencies

Libraries brought in via Cargo and npm at build time (such as `wry`, `tao`, `rusqlite`, `sysinfo`, `windows-sys`, `serde`, `include_dir`, `embed-resource`, React and Vite) **are not distributed as separate files**; their code is statically linked or bundled into the artifacts. Complete lists and versions:

- `Cargo.lock`
- `ui/package-lock.json`

Each dependency is governed by the license declared in its crate / package, mostly MIT or Apache-2.0.

## About signing

The upstream binaries above are **outside this project's signing scope**: they are not signed by the SignPath Foundation certificate, and do not imply any endorsement by SignPath Foundation. See [CODE_SIGNING_POLICY.en.md](CODE_SIGNING_POLICY.en.md).

## Icon and visual assets

`assets/minima.ico`, the `LogoMark` brand mark and the UI icon set (`ui/src/components/icons.tsx`) are all made by this project; no third-party icon assets are used.