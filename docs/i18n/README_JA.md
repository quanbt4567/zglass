# ZGlass

**[Tiếng Việt](../../README.md)** · **[English](README_EN.md)** · **[한국어](README_KO.md)** · **[日本語](README_JA.md)** · **[简体中文](README_ZH.md)**

ElectronやChromiumを一切使わず、純**Rust**（`eframe`/`egui` + `ratatui`）でLiquid Glass UIと統合AIアシスタントを備えた超軽量Zaloデスクトップクライアントです。

- **クイックリンク:** [公式サイト](https://zglass-web.vercel.app/) · [GitHub Releases](https://github.com/quanbt4567/zglass/releases) · [導入ガイド](../CAI_DAT.md)
- **Issue作成前の確認:** [機能と制限](../TINH_NANG.md) · [既知の問題](../DA_BIET.md) · [トラブルシューティング](../KHAC_PHUC_SU_CO.md)

![重要なお知らせ — 免責事項および知的財産権](../assets/warning-ja.svg)

> [!CAUTION]
> **免責事項:** 本プロジェクトは学習およびプロトコル互換性研究のみを目的とした**完全非営利のオープンソース**であり、**VNG Corporation および Zalo とは一切関係ありません**。72時間以内の削除対応方針は[法的事項と謝辞](#-法的事項と謝辞)をご覧ください。

![Windows上のZGlass Liquid GlassネイティブUI](../assets/demo-windows.png)

---

## ⚡ 実測パフォーマンス比較

| 指標 (Windows 11, x64) | 公式 Electron 版 | ZGlass (Rust Native) |
| :--- | :--- | :--- |
| **待機・通常チャット RAM** | 850 – 1,900 MB | **約 65 – 140 MB** *(メディアキャッシュ・Liquid Glass により変動)* |
| **常駐プロセス数** | 6 – 8 プロセス | **単一ネイティブプロセス (1個)** |
| **配布パッケージサイズ** | ~136 MB+ | **約 67 MB** *(Windows ポータブル `.exe`)* · **約 33 MB** *(macOS `.dmg`)* |
| **ウィンドウ起動時間** | 2.5 – 5.0 秒 | **約 0.15 – 0.4 秒** |
| **ランタイム依存** | Chromium + Node.js | **純ネイティブバイナリ**（ビデオ通話のみ `ffmpeg` 任意） |

> **測定条件:** Windows 11 x64、1アカウント（SQLite 約50–200スレッド、Liquid Glass 有効、ビデオ通話/FFmpeg 無効）。高解像度画像・動画の表示に伴いメモリは一時的に増加し、`mem_compact` により定期解放されます。

---

## ✨ 主な特徴

- **リアルタイムチャット＆メディア:** 1対1・グループ・My Cloud、引用返信、転送、リアクション、グループ投票（Polls）、UTF-16 `@メンション`、`Ctrl+V` / `Cmd+V` 画像貼り付け、スタンプ候補表示、40+形式の PDF/SVG/Office/圧縮/コード 内蔵プレビュー。
- **デュアル履歴同期 (Sync V2 / V1):** 純Rust製 iOS Sync V2（`#274`、デフォルトで Wasmtime 不要）と Android Sync V1（RSA-2048 + AES-256 + LZMA2）の自動フォールバック。
- **3層ストレージ管理＆マルチアカウント:** アカウント別 SQLite WAL（`accounts/<uin>_history.db`）、**メディア / キャッシュ / システム**容量の可視化・一括削除・保存先フォルダ移動。
- **4桁PINロック＆システムトレイ:** クイックロック（`Ctrl+L`）、アイドル/スリープ時の自動ロック、通知内容の秘匿、Windows/Linux トレイ常駐。
- **純Rust製 VoIP ＆ デュアルUI:** ZRTP・Opus音声・H.264映像通話、GUI（`egui`）/ TUI（`ratatui`）、ローカル REST/MCP サーバー、Rhai スクリプト、Telegram 双方向ブリッジ。

---

## 📥 インストールと使い方

**[GitHub Releases](https://github.com/quanbt4567/zglass/releases)** から各OS向けのビルド済みパッケージを入手できます:

| OS | パッケージ | 導入手順 |
| :--- | :--- | :--- |
| **Windows** | `.exe` インストーラー / ポータブル `.exe` | インストーラー実行、または `zglass.exe` を直接起動 |
| **macOS** | `.dmg` (`arm64`, `x86_64`, Universal) | `.dmg` を開き `zglass.app` を `/Applications` へコピー |
| **Linux** | `.deb`, `.rpm`, `.AppImage`, `.tar.gz` | パッケージ導入、または `chmod +x` 後に `.AppImage` を実行 |

| 主な CLI オプション | 説明 |
| :--- | :--- |
| `zglass --gui` | デスクトップ GUI で起動 *(デフォルト)* |
| `zglass --tui --qr` | ターミナル UI で起動しログイン QR を表示 |
| `zglass --data-dir <PATH> --gui` | セッション・DB・メディア・キャッシュの保存先を指定 |
| `zglass --logout` | 保存済みセッションを削除して終了 |

<details>
<summary><b>🛠️ ソースコードからビルド (Rust 1.75+ & CMake 3.15+)</b></summary>

```bash
git clone https://github.com/quanbt4567/zglass.git
cd zglass
CMAKE_POLICY_VERSION_MINIMUM=3.5 cargo build --release --locked --bin zglass
```
</details>

---

## 🔒 セキュリティとプライバシー

![セキュリティ警告 — セッション鍵とローカルデータ保護](../assets/security-ja.svg)

> [!CAUTION]
> - **セッション鍵の厳重管理 ([`SESSION_SECURITY.md`](../../SESSION_SECURITY.md)):** `session.json`（`v0.1.7` より `session_vault` により暗号化保存 — Windows DPAPI / macOS・Linux 環境鍵）には再認証なしでアカウントへアクセスできる `zpw_sek` / `zpw_enk` が含まれます。`session.json`、`*.db`、`app_settings.json`、`*.log` を**絶対に共有・Issue添付・Gitコミットしないでください**。漏洩時はスマホ版 Zalo から直ちにセッションを解除してください。
> - **ローカルファースト設計:** デフォルトの通信先は公式 Zalo サーバーのみです。**AIアシスタント**や **Telegram ブリッジ**をご自身で有効化した場合に限り、指定先へデータが送信されます。

---

## 🏆 主な貢献者 (Key Contributors)

| 貢献者 | GitHub | 主な貢献内容 |
| :--- | :--- | :--- |
| **TIPC1110** | [@TIPC1110](https://github.com/TIPC1110) | コア設計、VoIPエンジン、`egui` 基盤、連絡先/フィード、PINロック、3層ストレージ管理、リリース |
| **Đỗ Trung Thành** | [@thanhdo1110](https://github.com/thanhdo1110) | モジュラーGUI、Atom One Dark、MCP/REST API、予約送信、自動更新、25件以上のIssue修正 |
| **Thuong Tin** | [@thuongtin](https://github.com/thuongtin) | 10件のPR: `--data-dir`、macOSヘルパー、アトミック保存、メディアキャッシュ、メッセージID重複排除 |
| **コミュニティ主要貢献者** | [@cuongdm75](https://github.com/cuongdm75) · [@Fin12n](https://github.com/Fin12n) · [@hoanglong149](https://github.com/hoanglong149) · [@ngxccc](https://github.com/ngxccc) · [@TraiNguyenVan](https://github.com/TraiNguyenVan) · [@ducseul](https://github.com/ducseul) · [@gr219](https://github.com/gr219) · [@GrootTheDeveloper](https://github.com/GrootTheDeveloper) · [@minhngoc2512](https://github.com/minhngoc2512) · [@Leoaxo098](https://github.com/Leoaxo098) · [@ziq3](https://github.com/ziq3) · [@NamGTitm](https://github.com/NamGTitm) · [@Keinamvy](https://github.com/Keinamvy) · [@NguyenThoaizippro](https://github.com/NguyenThoaizippro) · [@thanhtrieunguyen](https://github.com/thanhtrieunguyen) · [@teexiii](https://github.com/teexiii) · [@Trinity030-dev](https://github.com/Trinity030-dev) · [@bangpham9706](https://github.com/bangpham9706) · [@khonloi](https://github.com/khonloi) | 純Rust Sync V2（`#274`）、macOS `Cmd+V`/`NSImage`（`#273`）、ミュート同期＆`download_dir`（`#269`, `#275`）、画像ズーム25%調整（`#282`）、Sync V2 / TUI LLMエージェント / Telegram連携（`@hoanglong149`）、ファイルカード/転送、Linux IME、マルチアカウント、トレイ、Twemoji＆投票 |

👉 貢献者一覧: **[GitHub Contributors](https://github.com/quanbt4567/zglass/graphs/contributors)** · アップストリーム **[ctdoteam1110/ctdozlite](https://github.com/ctdoteam1110/ctdozlite)**。

---

## 🙏 法的事項と謝辞

数千万人のユーザーを支えるプラットフォームを構築された **VNG Corporation** および **Zalo** 開発チームに深く敬意と感謝を表します。

- **独自実装と商標について:** すべてのコードはプロトコル互換性研究のため Rust でゼロから記述されており、リリース物に Zalo の固有バイナリは含まれません。`Zalo` の名称は互換対象を示す記述的用途にのみ使用しています。
- **第三者素材および72時間以内の対応:** テスト用スタンプ `src/assets/ami_fat_cat/` は権利者の要請があり次第直ちに削除し（旧 `web-bundle/` ディレクトリはリポジトリから完全削除済み）、VNG/Zalo や権利者からの正当な要請には **72時間以内に回答・対応**します。

## 📜 ライセンス

学習およびシステムエンジニアリング研究目的のもと、**[MIT](../../LICENSE-MIT) OR [Apache-2.0](../../LICENSE-APACHE)** のデュアルライセンスで配布されています。
