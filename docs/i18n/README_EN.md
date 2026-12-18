# ZGlass

**[Tiếng Việt](../../README.md)** · **[English](README_EN.md)** · **[한국어](README_KO.md)** · **[日本語](README_JA.md)** · **[简体中文](README_ZH.md)**

A lightweight, pure **Rust** Zalo Desktop client (`eframe`/`egui` + `ratatui`) featuring GPU Liquid Glass translucency, a built-in Full-Workspace AI Hub, and direct Zalo Web/PC API & WebSocket communication — **zero Electron, zero Chromium, zero Node.js**.

- **Quick Links:** [Website](https://zglass-web.vercel.app/) · [GitHub Releases](https://github.com/quanbt4567/zglass/releases) · [Install Guide](../CAI_DAT.md)
- **Before Opening an Issue:** [Features & Limits](../TINH_NANG.md) · [Known Issues](../DA_BIET.md) · [Troubleshooting](../KHAC_PHUC_SU_CO.md)

![Important Legal Disclaimer & IP Notice](../assets/warning-en.svg)

> [!CAUTION]
> **Disclaimer:** Developed strictly for educational and protocol-interoperability research. **100% non-commercial** (no fees, ads, or telemetry) and **not affiliated with VNG Corporation or Zalo**. Full legal & 72h takedown terms in [Legal & Acknowledgements](#-legal--acknowledgements).

![ZGlass Liquid Glass Native UI on Windows](../assets/demo-windows.png)

---

## What's New in ZGlass

- **GPU Liquid Glass & Global Chat Wallpapers:** Real-time `eframe`/`glow` frosted glass UI with 4 curated dark-center Liquid Glass wallpapers, per-thread or all-chats wallpaper controls, and backdrop dimness slider (`10%–80%`).
- **Full-Workspace AI Hub & Inline Chat AI:** Dedicated **✨ AI** tab with full conversation/unread/pinned/schedule visibility and 1-click confirmed actions (open chat, draft/send message, schedule, pin, move category, mark read, save to Cloud, switch wallpaper); supports Gemini, Claude, OpenAI, Groq, DeepSeek, OpenRouter, and local Ollama.
- **4-Tab Group Board, Quick Media/File/Link Actions & Native Copy Image:** Zalo-style Group Board (*Pinned Messages / Polls / Calendar / Notes*), jump-to-original-message & quick actions in the right sidebar, and real OS clipboard image copy (`Ctrl+C` / `Ctrl+V`).
- **Hardened Local Security & Upstream Base:** Built on `ctdozlite` with loopback-only (`127.0.0.1`) Bearer-authenticated REST/MCP server (constant-time token check, cross-origin blocked), sandboxed Rhai scripting limits, Pure-Rust Sync V2 ([#274](https://github.com/ctdoteam1110/ctdozlite/pull/274)), and `session_vault` encryption.

## ⚡ Real-World Performance

| Metric (Windows 11, x64) | Official Electron Client | ZGlass (Rust Native) |
| :--- | :--- | :--- |
| **Typical Idle / Chat RAM** | 850 – 1,900 MB | **~65 – 140 MB** *(varies with media cache & Liquid Glass)* |
| **Background Processes** | 6 – 8 processes | **1 single native process** |
| **Release Package Size** | ~136 MB+ | **~67 MB** *(Windows Portable `.exe`)* · **~33 MB** *(macOS `.dmg`)* |
| **Cold Window Startup** | 2.5 – 5.0 s | **~0.15 – 0.4 s** |
| **Runtime Dependencies** | Chromium + Node.js | **Pure native binary** (optional `ffmpeg` for video calls) |

> **Measurement Conditions:** Windows 11 x64, 1 account (~50–200 threads in SQLite, Liquid Glass enabled, no active video call/FFmpeg). Memory scales temporarily as HD photos/videos are cached and is periodically compacted by `mem_compact`.

---

## ✨ Key Highlights

- **Real-Time Messaging & Rich Media:** 1-on-1, Groups, My Cloud, quote-replies, forwarding, reactions (`❤️` hover bar), Group Polls, UTF-16 `@mention`, `Ctrl+V` / `Cmd+V` clipboard images, Vietnamese sticker auto-suggest, and built-in 40+ format PDF/SVG/Office/Archive/Code preview.
- **Dual Mobile History Sync:** Pure-Rust iOS Sync V2 ([#274](https://github.com/ctdoteam1110/ctdozlite/pull/274), no Wasmtime required by default) with automatic fallback to Android Sync V1 (RSA-2048 + AES-256 + LZMA2).
- **3-Tier Storage Manager & Multi-Account:** Per-account SQLite WAL (`accounts/<uin>_history.db`), separated **Media / Cache / System** storage breakdown, one-click cache cleanup, and storage folder relocation.
- **4-Digit PIN App Lock & System Tray:** Quick lock (`Ctrl+L`), idle/sleep auto-lock, redacted notifications, and native Windows/Linux system tray support.
- **Pure Rust 1-on-1 VoIP:** Native signaling, ZRTP handshake, `cpal` + `opus` audio, and H.264 RTP/RTCP video calls.
- **GUI + TUI + Automation:** Desktop `egui` (Dark/Light) or terminal `ratatui` UI, local REST/MCP JSON-RPC 2.0 server, Rhai scripts, scheduled messages, and 2-way Telegram ↔ Zalo bridge.

---

## 📥 Installation & Quick Start

Download prebuilt packages from **[GitHub Releases](https://github.com/quanbt4567/zglass/releases)**:

| OS | Package | Quick Start |
| :--- | :--- | :--- |
| **Windows** | `.exe` Setup / Portable `.exe` | Run installer or launch `zglass.exe` directly |
| **macOS** | `.dmg` (`arm64`, `x86_64`, Universal) | Mount `.dmg` and drag `zglass.app` to `/Applications` |
| **Linux** | `.deb`, `.rpm`, `.AppImage`, `.tar.gz` | Install via `apt`/`dnf` or `chmod +x` and run `.AppImage` |

| CLI Command | Description |
| :--- | :--- |
| `zglass --gui` | Launch desktop GUI *(default)* |
| `zglass --tui --qr` | Launch Terminal UI and request login QR immediately |
| `zglass --data-dir <PATH> --gui` | Use a custom folder for session, DB, media, and cache |
| `zglass --logout` | Clear saved local session and exit |

<details>
<summary><b>🛠️ Build from Source (Rust 1.75+ & CMake 3.15+)</b></summary>

```bash
git clone https://github.com/quanbt4567/zglass.git
cd zglass
CMAKE_POLICY_VERSION_MINIMUM=3.5 cargo build --release --locked --bin zglass
```
</details>

---

## 🔒 Security & Data Privacy

![Security Warning — Session Credentials & Privacy](../assets/security-en.svg)

> [!CAUTION]
> - **Protect [`SESSION_SECURITY.md`](../../SESSION_SECURITY.md):** `session.json` (encrypted at rest from `v0.1.7` via `session_vault` — Windows DPAPI; machine/user-bound AEAD on macOS/Linux) stores live tokens (`zpw_sek`, `zpw_enk`, IMEI) granting immediate session access. **Never share, attach to Issues, or commit** `session.json`, `*.db`, `app_settings.json`, or `*.log`. If exposed, revoke the session immediately from Zalo Mobile (*Settings → Account & Security → Login History*).
> - **Local-First Privacy:** By default, `zglass` connects only to official Zalo endpoints. Chat content is sent externally **only** if you explicitly enable the **AI Assistant** or **Telegram Bridge**.

---

## 🏆 Key Contributors

| Contributor | GitHub | Key Contributions |
| :--- | :--- | :--- |
| **TIPC1110** | [@TIPC1110](https://github.com/TIPC1110) | Core architecture, VoIP engine, `egui` shell, Contacts/Feed, App Lock, 3-tier Storage Manager & releases |
| **Đỗ Trung Thành** | [@thanhdo1110](https://github.com/thanhdo1110) | Modular GUI, Atom One Dark, MCP/REST API, Message Scheduler, Auto-Updater & 25+ Issue fixes |
| **Thuong Tin** | [@thuongtin](https://github.com/thuongtin) | 10 PRs: `--data-dir`, macOS helpers, atomic session, media cache, updater, message identity & quote jump |
| **Community Core** | [@cuongdm75](https://github.com/cuongdm75) · [@Fin12n](https://github.com/Fin12n) · [@hoanglong149](https://github.com/hoanglong149) · [@ngxccc](https://github.com/ngxccc) · [@TraiNguyenVan](https://github.com/TraiNguyenVan) · [@ducseul](https://github.com/ducseul) · [@gr219](https://github.com/gr219) · [@GrootTheDeveloper](https://github.com/GrootTheDeveloper) · [@minhngoc2512](https://github.com/minhngoc2512) · [@Leoaxo098](https://github.com/Leoaxo098) · [@ziq3](https://github.com/ziq3) · [@NamGTitm](https://github.com/NamGTitm) · [@Keinamvy](https://github.com/Keinamvy) · [@NguyenThoaizippro](https://github.com/NguyenThoaizippro) · [@thanhtrieunguyen](https://github.com/thanhtrieunguyen) · [@teexiii](https://github.com/teexiii) · [@Trinity030-dev](https://github.com/Trinity030-dev) · [@bangpham9706](https://github.com/bangpham9706) · [@khonloi](https://github.com/khonloi) | Pure-Rust Sync V2 (`#274`), macOS `Cmd+V`/`NSImage` (`#273`), mute sync & `download_dir` (`#269`, `#275`), 25%-notch image zoom (`#282`), Sync V2 / TUI LLM Agent / Telegram bridge (`@hoanglong149`), quote/forward/file cards, Linux IME, multi-account, Tray, Twemoji & Polls |

👉 Full contributors list on **[GitHub Contributors](https://github.com/quanbt4567/zglass/graphs/contributors)** and upstream project **[ctdoteam1110/ctdozlite](https://github.com/ctdoteam1110/ctdozlite)**.

---

## 🙏 Legal & Acknowledgements

We thank **VNG Corporation** and the **Zalo** team for building the platform serving millions of users.

- **Independent Reimplementation & Trademarks:** Written from scratch in Rust via static protocol study for interoperability research. We claim no rights to the `Zalo` name/logo (used descriptively only) and redistribute no Zalo binaries in releases.
- **Third-Party Assets:** UI test stickers in `src/assets/ami_fat_cat/` belong to their respective owners and will be **removed immediately** upon request. The legacy `web-bundle/` directory has been removed from this repository.
- **72-Hour Takedown Commitment:** Legitimate requests from VNG Corporation, Zalo representatives, or rights holders via **GitHub Issues** or maintainer email will receive a response and action within **72 hours**.

## 📜 License

Dual-licensed under **[MIT](../../LICENSE-MIT) OR [Apache-2.0](../../LICENSE-APACHE)** for educational and systems-engineering research.
