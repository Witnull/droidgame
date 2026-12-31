<div align="center">

# DroidGame

**A gaming- and multi-instance-focused fork of [Tinydroid](https://github.com/zhinea/tinydroid) — Android 11 for Windows and Linux without a VM.**

[![Build Linux & Windows](https://github.com/Witnull/droidgame/actions/workflows/test.yml/badge.svg)](https://github.com/Witnull/droidgame/actions/workflows/test.yml)
[![Latest Release](https://img.shields.io/github/v/release/Witnull/droidgame?include_prereleases&label=download)](https://github.com/Witnull/droidgame/releases/tag/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-blue)](#quick-start)
[![Android](https://img.shields.io/badge/Android-11%20(API%2030)-2747FF)](#how-tinydroid-works)
[![License](https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0-orange)](LICENSE)

No virtual machines. No Hyper-V or BIOS virtualization required. Like [Wine](https://www.winehq.org) for Android apps: an idle device uses ~5–6 MB of RAM and boots in a fraction of a second, while Game Mode unlocks discrete GPU acceleration and multi-threaded ARM64 JIT execution.

[Showcase](#showcase) · [What This Fork Adds](#what-this-fork-adds-on-top-of-tinydroid) · [Quick Start](#quick-start) · [Gaming & CLI](#gaming--cli) · [Multi-Device & MCP](#multi-device-manydroid--mcp) · [How Tinydroid Works](#how-tinydroid-works) · [Limitations](#limitations)

</div>

---

## Showcase

<div align="center">

https://github.com/user-attachments/assets/051a0af8-fe4a-4d04-8b74-9087cb977ffa

https://github.com/user-attachments/assets/767933862-a68f3520-8ac1-43ae-a1c1-face820b1ec8

</div>

<table align="center">
  <tr>
    <td align="center" width="50%">
      <img src="assets/demo.png" alt="Dislyte battle running inside Tinydroid game mode on Windows" height="520">
      <br>
      <sub><b>Game Mode</b> — 3D gaming on Windows with discrete GPU &amp; multi-core JIT</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/demo-ui.png" alt="Lightweight native Windows UI running at 5 MB RAM with compact SVG toolbar" height="520">
      <br>
      <sub><b>Native Desktop UI</b> — ~5 MB idle RAM with compact collapsible Lucide SVG toolbar</sub>
    </td>
  </tr>
</table>

---

## What This Fork Adds on Top of Tinydroid

This repository is a fork of [zhinea/tinydroid](https://github.com/zhinea/tinydroid) combining [Manydroid](https://github.com/MaxUaLLM/manydroid) multi-instance workflows with gaming, performance, and desktop UX upgrades:

- **ARM64 JIT & Graphics Upgrades**
  - **Windows ANGLE-on-Vulkan OpenGL ES 3.2** backend with native hardware ASTC LDR support, persistent shader blob caching, fence-synced swapchain presentation, and a WGL fallback toggle in Settings.
  - Native Android **Vulkan (`libvulkan.so`) passthrough** directly to the host Vulkan driver.
  - 16-entry, 256-byte-aligned Return Address Stack (`RAS`) in the ARM64→x86-64 JIT for faster indirect/return dispatch, plus expanded native worker concurrency (`16` JIT hands).
  - Full software OpenGL ES **ASTC LDR** texture decoding across all 28 ASTC block sizes for CPU-rendered fallback.
  - Automatic discrete GPU selection (NVIDIA Optimus / AMD Switchable), expanded game-mode heap limits, and 60–120 FPS / dynamic pacing.
- **Sessions & Portable Multi-Instance Storage**
  - Built-in **Sessions pop-out UI** inside `tinydroid.exe` to **Switch**, open in a **New Window**, **Create**, **Duplicate**, **Rename**, and **Delete** isolated device sessions—synced with `manydroid`.
  - Self-contained portable data folder layout inside the extracted directory (delete the folder to uninstall cleanly), plus one-click **smart folder migration**.
- **Refined Native Windows UI & Auto-Updates**
  - Streamlined compact bottom bar + collapsible, rotation-safe right-hand **Lucide SVG** toolbar (APK picker, keymap editor, rotate, vertical volume slider popout in both Windows and `--serve` web UI, screenshot, network toggle, FPS & graphics settings, fullscreen, and optional smooth animations).
  - Dedicated **Update** button with live badge checking the latest GitHub Actions build and performing clean, zero-residue in-place updates on restart.
- **Game Compatibility, Controls & WebView Reliability**
  - Upgraded on-screen **keymap editor** (`+Key` click-to-assign flow, drag, scale, delete badge, adjustable opacity, HUD) with keyboard & **mouse button** bindings (`LMB`, `RMB`, `MMB`, `M4`, `M5`), smooth **WASD swipe-and-hold** virtual stick control, and built-in presets (`moba`, `racing`, `rpg`).
  - Android 11+ `<queries>` manifest visibility and second-process `startService` support (with provider-backed service deferral).
  - Automatic **Windows Edge WebView2** fallback when Google Chrome/Chromium isn't installed (avoiding headless Brave hangs and Shields blocking in-app login challenges).
  - Direct install for `.apk`, `.xapk`, `.apks`, `.apkm`, `.apk+`, and split `.zip` bundles.
- **Multi-Device Shelf (`manydroid`) & MCP Server**
  - Run dozens of isolated Android instances side by side in a browser tab with synchronized input, snapshots, templates, per-device ADB ports, and an MCP server for AI agents.

---

## Quick Start

### Download Prebuilt Packages

Prebuilt binaries for **Windows 10/11 (x86-64)** and **Linux (x86-64, glibc 2.35+)** are published automatically on every push:

1. Download the archive for your OS from the [**Latest Build Release**](https://github.com/Witnull/droidgame/releases/tag/latest).
2. Extract the entire archive to a folder (keep `image/` beside `tinydroid` / `manydroid`).
3. Launch:
   - **Single native device (Windows):** double-click `tinydroid.exe` and drag-and-drop any `.apk` / `.xapk` onto the window.
   - **Multi-device manager (Windows & Linux):** run `manydroid` and open `http://localhost:9100`.

### Build from Source

On Linux with Rust, Clang, `lld`, and Python 3 installed:

```sh
git clone https://github.com/Witnull/droidgame.git
cd droidgame
tools/package.sh out linux windows
```

This downloads the base system image (~36 MB), rebuilds `tinydroid.dex` if `javac` and Android `d8` are available, and outputs ready-to-run packages under `out/`. See [docs/manager.md](docs/manager.md#building) and [docs/building.md](docs/building.md) for detailed build instructions.

---

## Gaming & CLI

Launch `tinydroid` directly from the terminal for full control over rendering, orientation, controls, and networking:

```sh
tinydroid.exe game.xapk --game --force-landscape --keymap moba --fps 60
```

| Flag | Description |
| :--- | :--- |
| `--game` / `--no-game` | Force game mode on (expanded heap, 60+ FPS pacing, no memory compression) or off |
| `--force-landscape` | Lock device orientation to landscape even for portrait-declared activities |
| `--keymap <preset>` | Apply a built-in keyboard preset (`moba`, `racing`, `rpg`) when no custom map exists |
| `--fps <N \| dynamic>` | Target frame rate (`30`, `60`, `90`, `120`, or `dynamic`) |
| `--gl <auto \| gpu \| cpu>` | Choose host GPU or software OpenGL ES renderer |
| `--serve <PORT>` | Stream the screen and controls to a local web browser |
| `--proxy <URL>` | Route traffic through an HTTP proxy (`http://user:pass@host:port`) |
| `--adb [PORT]` | Expose an ADB server on the given port (default `5555`) |
| `--share <DIR>` | Mount a host directory inside Android at `/sdcard/Computer` |
| `--no-telemetry` | Disable optional diagnostic statistics |

**Shortcuts:** `F11` / `Alt+Enter` fullscreen · `F10` FPS overlay · `Ctrl+R` rotate · `Ctrl+Shift+F9` keymap editor.

### For App Developers (ADB)

```sh
adb connect localhost:5555
adb install app-debug.apk
adb logcat
```

Android Studio, Gradle, Flutter, and React Native detect the device via ADB (`logcat`, `am instrument`, `run-as`, `forward`, `reverse`, and `10.0.2.2` host loopback). See [docs/usage.md](docs/usage.md#developing-with-adb).

---

## Multi-Device (`manydroid`) & MCP

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/wall-dark.png">
  <img src="docs/images/wall-light.png" alt="Manydroid browser shelf managing multiple Android devices side by side">
</picture>

Manage fleets of devices from the web UI (`http://localhost:9100`), CLI, ADB, or an AI agent via MCP:

```sh
manydroid new 5 --name farm size=720x1280
manydroid start all
manydroid install app.xapk --to all
manydroid template farm-1 base
manydroid new 20 --from base
```

Connect any MCP-compatible client (`claude`, Cursor, etc.) via stdio or HTTP (`http://localhost:9100/mcp`):

```json
{
  "mcpServers": {
    "manydroid": {
      "command": "/path/to/manydroid",
      "args": ["mcp"]
    }
  }
}
```

See [docs/manager.md](docs/manager.md) for the complete CLI and MCP tool reference.

---

## How Tinydroid Works

Emulators run an entire phone: a guest kernel, virtual drivers, and hundreds of background processes. Tinydroid leaves the phone out and keeps only what Android apps see:

| [Markor](https://f-droid.org/packages/net.gsantner.markor/) on Android 11 | Android Studio Emulator | Tinydroid |
| :--- | :--- | :--- |
| Memory | 2,962 MB | 6 MB |
| On disk | 3.2 GB | 120 MB |
| Virtualization | Required for speed | Not needed |

- **One process:** The AOSP 11 framework runs on a custom DEX VM + JIT alongside the app.
- **ARM64 translation:** Native ARM64 libraries are JIT-translated to x86-64 on the fly; Linux syscalls are answered directly by the host runtime.
- **Lazy system services:** Windows, text, OpenGL ES 3, H.264/H.265 video, and audio are implemented in Rust and Java and allocate memory only when used.
- **Idle memory packing:** Untouched memory pages are compressed when idle and unpacked on demand.

### Footprint

Measured on Linux (resident memory):

| Workload | Memory / Startup |
| :--- | :--- |
| Idle home screen (single device) | ~5 MB RAM |
| 20 idle devices together | ~102 MB RAM (~0.2 s startup) |
| Lightweight productivity apps | 9–13 MB each |
| Lightweight OpenGL games (2048) | 60–76 MB each |
| Heavy 3D Unity / Unreal games | Scales with game assets & textures |

See [docs/architecture.md](docs/architecture.md) for the deep dive.

---

## Limitations

- **Android 11 / ARM64-only** — 32-bit-only (`armeabi-v7a`) native libraries, camera, and Bluetooth are not supported.
- **No Play Integrity / Anti-Cheat Attestation** — Banking apps and games requiring certified Play Integrity, SafetyNet, or kernel anti-cheat are not supported.
- **HTTP Proxy Only** — UDP/QUIC traffic does not traverse HTTP proxies.

---

## Credits & License

Built on [Tinydroid](https://github.com/zhinea/tinydroid) (by [@zhinea](https://github.com/zhinea)) and [Manydroid](https://github.com/MaxUaLLM/manydroid). Please report issues specific to this fork in [this repository's issue tracker](https://github.com/Witnull/droidgame/issues) rather than upstream.

Licensed under [PolyForm Noncommercial License 1.0.0](LICENSE) (with upstream's solo-developer permission; see [NOTICE](NOTICE) for commercial licensing and third-party attributions).

*Android is a trademark of Google LLC. This project is independent and not affiliated with or endorsed by Google.*
