# Privacy Policy

[简体中文](PRIVACY.md) · **English**

Minima runs locally. It collects no telemetry and uploads nothing. The only outbound requests are the two kinds listed below; apart from them the program **transmits no information to any other networked system**.

## Outbound requests

The program issues an `HTTPS GET` after startup, plus a rules-sync request every 6 hours. The target URLs are built-in private fixed addresses (stored encoded in the program, never shown in plain text in source, docs or UI):

- What is sent: standard HTTP request headers only (including your IP address, which is unavoidable for any network request)
- What is not sent: device name, user name, hardware information, usage habits, installed-software list, any telemetry or analytics ID
- The server only sees a plain file request and performs no cross-request profiling

The two kinds of requests serve:

| Request | Purpose | Notes |
| :--- | :--- | :--- |
| Update check | New-version check and notification | Notify only by default; automatic download/install is OFF by default |
| Game-rules sync | Updates the rules files under `%LOCALAPPDATA%\Minima\rules\` | Overwrites built-in rules only when the cloud `version` is newer, keeping user-defined rules |

If you use the program offline, it generates no network traffic at all.

## Data that is never uploaded

All of the following is written only to the local `%LOCALAPPDATA%\Minima\` and never leaves your computer:

- System health score and performance sample history
- Process, startup-item, service and driver lists
- Changes and backups made to the registry, services and power plans (used for restore)
- Game session records
- Runtime logs

## What is not collected

This project has **no**: account system, telemetry reporting, automatic crash reporting, advertising SDK, analytics tracking, or user profiling.

## Third-party components

The program bundles `PresentMon.exe` (Intel, MIT license) for frame-rate capture. That tool does not access the network; it runs locally, reads system present events and returns results to the main program through a local process pipe.

The installer contains `WebView2Loader.dll` (Microsoft), used only to load the WebView2 runtime already installed on the system.

## Contact

For privacy questions, please open an issue in the repository: <https://github.com/swszzs/Minima-control/issues>