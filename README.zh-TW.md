<p align="center">
  <img alt="OpenLoka — 專為一般筆電打造的零 Python、本地優先桌面 AI 工作室" src="assets/brand/readme-banner.png" width="100%">
</p>

<h1 align="center">OpenLoka</h1>

<p align="center">
  <b>專為一般筆電打造的零 Python、純 Rust 本地 AI 桌面工作室。</b><br>
  100% 離線運行大模型對話、多模態看圖、生圖／影片創作與專案知識庫 —— 免帳號、零遙測、免折騰參數。
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>繁體中文</strong> | <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/License-AGPL--3.0-blue.svg"></a>
  <a href="https://github.com/tradex-tech/openloka/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/tradex-tech/openloka?color=0078D6&label=Release"></a>
  <a href="#立即開始"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6.svg"></a>
  <a href="#系統架構"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Rust%20%7C%20Tauri%20v2%20%7C%20React%2019-orange.svg"></a>
</p>

<p align="center">
  <a href="#立即開始">立即下載</a> •
  <a href="#核心特色">核心特色</a> •
  <a href="#為什麼選擇-openloka">為什麼選 OpenLoka</a> •
  <a href="#畫面預覽">畫面預覽</a> •
  <a href="#常見問題faq">常見問題</a> •
  <a href="#使用教學">使用教學</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoka 本地大模型對話工作室（專案群組、程式碼高亮與 GPU/P-Core/NVMe 即時算力讀數）" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

## 立即開始

下載原生 OpenLoka 安裝檔（約 10 MB，純 Rust 單一執行底座 —— **完全不需要安裝 Python、`uv` 或 Conda 環境**）：

| 作業系統 | 安裝包類型 | 下載連結 |
| :--- | :--- | :--- |
| **Windows 10 / 11 (x64)** | 標準安裝檔（`.exe`，推薦一般使用者） | **[下載最新正式版](https://github.com/tradex-tech/openloka/releases/latest)** |
| **Windows 10 / 11 (x64)** | 企業部署安裝檔（`.msi`） | **[下載最新正式版](https://github.com/tradex-tech/openloka/releases/latest)** |

> 電腦裡已經裝過 **Ollama** 或 **LM Studio**？打開「**模型庫 → 掃描本機 + Ollama / LM Studio**」，就能以**唯讀、零拷貝**方式直接啟動既有 GGUF 模型，不重複佔用任何硬碟空間。

---

## 核心特色

OpenLoka **100% 於本機運行**，全面支援 **NVIDIA CUDA、Intel Arc / AMD Vulkan、UMA 整合核顯與 CPU**，讓一般 16–32 GB 記憶體的筆電也能開箱流暢使用。

- **主流開源模型開箱即跑**：原生支援最新 GGUF 與多模態／擴散模型 —— **Qwen4**（支援大體積逐層詞表 SSD 按需延遲載入）、**Gemma 4**、**DeepSeek**、**Qwen3 / Qwen3-VL**、**Llama 3.3**、**Qwen-Image-2.1**、**FLUX.2 [klein]**、**Z-Image-Turbo** 與 **Wan 2.2** 影片生成。
- **專為一般筆電與核顯深度調校**：自動偵測 Intel Arc WDDM 共享顯存與 CPU P-Core 效能核，開啟 **UMA 全 GPU 直讀**（32 GB Intel Arc 筆電實測 `Gemma-4-26B` Prefill 達 `281 tok/s`、Decode 達 `14.18 tok/s`），並支援 80B–120B 稀疏 MoE 三層串流越級運行。
- **下載前預演（Pre-Flight Fit）與無感自動加速**：下載 20+ GB 大模型前，僅讀取 `<= 8 MiB` 遠端檔頭即可精準試算本機記憶體配置與流暢度評級；下載模型時**自動配對並捆綁官方校驗的投機解碼草稿模型或 4 步 Lightning LoRA 加速包**（生圖最高提速 `6.7x`，並由 5 秒實測守門員把關），一般使用者完全不必自己研究加速參數。
- **零顯存爭搶離線專案知識庫（RAG）**：多語系 Embedding 與 Cross-Encoder 精排引擎固定運行於 **CPU P-Core 副通道（`+0.0 MiB` GPU 顯存佔用，檢索 `< 150 ms`）**，絕不把顯卡上的大模型擠出記憶體；純 Rust 解析 **PDF 表格、掃描件離線 OCR、凍結表頭 Excel `.xlsx/.csv`、Word `.docx`、Markdown 與程式碼**，並支援「嚴謹依據模式」防幻覺拒答。
- **Local Studio 2.0（零 Python 影像、影片與日常工具箱）**：整合文生圖、指令改圖、秒級無損熱機取消、`Wan 2.2` AI 影片工坊（含 RIFE 補幀與原生 `.mp4` 輸出），並內建離線**證件照製作、離線 OCR、人像修復、AI 無痕改字、智慧去背、物件消除與 Real-ESRGAN 無損放大**。
- **系統安全與模型特性清晰解耦**：內建 5 層零遙測本機安全盾（Git LFS SHA-256 強校驗、GGUF 檔頭與 `chat_template` 注入稽核、ONNX 防路徑穿越、MCP 本地工具強制人工核准），精準攔截仿冒帳號與 `.exe` 等真實系統威脅；同時對 `Uncensored` / `Abliterated` 等**無限制版**模型保持完全中立，以獨立特性徽章清晰標示、正常一鍵下載。
- **OpenAI + Anthropic 雙協定本地 API 網關**：於 `http://127.0.0.1:11435` 同時提供 OpenAI（`/v1`）與 Anthropic Messages 介面（支援 Tool Calling、Thinking 串流、請求自動喚醒與閒置釋放顯存），幾秒內接上 **Cursor、Claude Code、OpenCode、Codex 與 Magpie**。

---

## 為什麼選擇 OpenLoka？

| 一般使用者的真實痛點 | 常見本地 AI 工具 | OpenLoka |
| :--- | :--- | :--- |
| **環境安裝繁瑣、Python 依賴常報錯** | 啟動需拉取數 GB Python / `uv` / wheel，易被防毒攔截或版本衝突 | **純 Rust 原生桌面應用** —— 零 Python、秒開即用、乾淨不殘留 |
| **核顯筆電跑 26B–30B 模型容易閃退或極慢** | 誤判 Windows 共享顯存上限，或被迫退回慢速純 CPU 模式 | **UMA 全 GPU 直讀**（Intel Arc 預填充快 `5.9x`）＋ 大詞表 SSD 按需讀取 ＋ 三層 MoE 串流 |
| **抓幾十 GB 模型像開盲盒** | 等半小時下載完，啟動那一刻才發現記憶體不夠 | **Pre-Flight Fit** 下載前僅讀 `<= 8 MiB` 檔頭，提前算出適配分數與顯存分配 |
| **看不懂各種量化與加速外掛怎麼配** | 需要自己找對應的草稿模型或 LoRA 並手動調步數與參數 | **自動捆綁配對加速** ＋ 5 秒實測守門員 ＋ 硬體感知 LMArena 排行榜 |
| **一開知識庫就把大模型擠出顯存、表格亂編數字** | 檢索模型搶佔 GPU 顯存；表格切碎丟失表頭導致瞎編數據 | **CPU P-Core 零顯存爭搶 RAG（`< 150 ms`）**、Excel/PDF 凍結表頭、離線 OCR 與防幻覺拒答 |
| **多套工具重複存模型塞爆硬碟** | 每個軟體各自維護獨立模型目錄 | **零拷貝唯讀接管**本機既有 Ollama、LM Studio 與自訂模型資料夾 |
| **強制綁定帳號與背景遙測上傳** | 要求登入雲端帳號，或在背景偷偷回傳使用數據 | **免帳號、100% 離線零遙測**，採用 **[AGPL-3.0](LICENSE)** 開源（另提供 [企業／OEM 商業雙重授權](COMMERCIAL.md)） |

---

## 畫面預覽

*所有截圖皆會自動跟隨你的 GitHub 淺色／深色外觀切換。*

### 模型庫、LMArena 即時排行與 Pre-Flight 預演
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoka GGUF 模型搜尋、LMArena 排行榜與 Pre-Flight Fit 下載前預演介面" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 即時硬體算力監控與熱插拔引擎管理
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoka GPU、P-Core 與 NVMe 即時監控及熱插拔 llama.cpp 引擎管理介面" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### OpenAI + Anthropic 雙協定本地 API 網關
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoka 本地 OpenAI 與 Anthropic 相容 API 網關（支援 Cursor、Claude Code、OpenCode 一鍵接入）" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 常見問題（FAQ）

<details>
<summary><b>沒有 NVIDIA 獨立顯卡（例如 Intel Core Ultra / Arc 核顯輕薄筆電）也能順跑嗎？</b></summary>

可以。OpenLoka 專為日常核顯與混合架構筆電打造，自動識別 Intel Arc WDDM 共享顯存與 P-Core 效能核，並啟用 UMA 全 GPU 直讀與非對稱長文 KV 量化。32 GB 記憶體的 Intel Arc 140T 筆電不僅能極速運行 8B–14B 模型，也能全 GPU 流暢運行 `Gemma-4-26B-A4B`（Prefill `281 tok/s`、Decode `14.18 tok/s`）及 30B+ 稀疏 MoE 模型。
</details>

<details>
<summary><b>專案知識庫（RAG）支援哪些檔案？檢索時會把顯卡上的大模型擠掉或亂編數字嗎？</b></summary>

完全不佔用 GPU 顯存。OpenLoka 將多語系 Embedding 與 Cross-Encoder Reranker 固定在 CPU P-Core 運行（`+0.0 MiB` GPU 顯存），主模型全程在 GPU 保持熱駐留；純 Rust 原生支援 PDF（含多欄表格與掃描件自動離線 OCR）、Excel（`.xlsx/.xls/.ods/.csv` 凍結表頭）、Word（`.docx`）、Markdown 與各語言程式碼，開啟「嚴謹依據模式」後無依據直接拒答，不瞎編數據。
</details>

<details>
<summary><b>如何把 Cursor、Claude Code 或 OpenCode 接到 OpenLoka？</b></summary>

打開「API 接入」分頁複製現成設定即可。OpenLoka 同時提供 OpenAI 相容端點（`http://127.0.0.1:11435/v1`）與 Anthropic Messages 端點（`http://127.0.0.1:11435`），並支援收到請求自動喚醒模型、閒置自動釋放顯存。詳見 [API 接入教學](guides/API-INTEGRATION.md)。
</details>

<details>
<summary><b>OpenLoka 會上傳我的對話、文件或電腦硬體規格嗎？</b></summary>

絕對不會。OpenLoka 採 **100% 本地優先、零遙測** 設計，所有對話、知識庫文件、創作素材與硬體適配計算皆在本機完成，發往 HuggingFace / ModelScope 的模型搜尋請求也不攜帶任何硬體指紋。
</details>

---

## 使用教學

- **[快速上手指南（英文）](guides/QUICKSTART.md)** — 首次啟動、零拷貝複用 Ollama / LM Studio 模型、Pre-Flight 預演與專案群組整理。
- **[外部工具 API 接入教學（英文）](guides/API-INTEGRATION.md)** — 將 **Cursor**、**Claude Code (CC Switch)**、**OpenCode** 與 **Magpie** 接入 `http://127.0.0.1:11435`。
- **[Intel Arc 核顯與 MoE 調校指南（英文）](guides/INTEL-ARC-TUNING.md)** — Intel Core Ultra 筆電最佳化實戰（共享顯存設定、P-Core 執行緒與 30B+ MoE 順跑技巧）。

---

## 從原始碼建置

**環境需求**：Node.js 22+、`pnpm` 10+、Rust stable 工具鏈（Windows MSVC）與 Visual Studio C++ Build Tools。

```bash
pnpm install

# 啟動開發模式桌面應用
pnpm tauri dev

# 執行前端與 Rust 完整品質檢查
pnpm check:emoji
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# 打包正式版 Windows 執行檔與安裝包（.exe / .msi）
pnpm tauri build
```

---

## 系統架構

OpenLoka 採用單向依賴的 **三層 Cargo Workspace** 搭配 **Feature-Sliced React 19** 前端（完整版本演進紀錄請見 [CHANGELOG.md](CHANGELOG.md)）：

```text
openloka/
├── crates/
│   ├── openloka-core/      # 純核心領域邏輯（零 I/O）：GGUF v2 解析、Auto-Tiering 與 UMA 規劃器、三軌 RAG 契約、安全與 ModelTrait 分類器、TS 型別生成（ts-rs）
│   └── openloka-runtime/   # 硬體探測（DXGI/PDH/P-Core）、三通道 ResourceGovernor、熱插拔引擎、Local Studio 2.0、混合精排 RAG 與 .loka-kb、Axum 網關、SQLite WAL
├── src-tauri/              # 薄層 Tauri v2 桌面殼層：IPC 指令、系統匣常駐、單實例保護、Windows Job Object 進程生命週期守護
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next（en-US / zh-TW / zh-CN）
```

---

## 貢獻、資安與企業／OEM 商業授權

- **參與貢獻與資安回報**：提交 Pull Request 前請先閱讀 [CONTRIBUTING.md](CONTRIBUTING.md)；若發現資安漏洞請依 [SECURITY.md](SECURITY.md) 私密通報。
- **開源與雙重授權**：OpenLoka 由 **[躍創科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 開發維護，Community 社群版採用 **[GNU AGPL v3.0 (`AGPL-3.0-only`)](LICENSE)** 開源授權，並提供 **[企業與 OEM 商業雙重授權](COMMERCIAL.md)**；品牌使用與禁止冒名轉售規範請見 **[TRADEMARK.md](TRADEMARK.md)**。
- **Enterprise 企業治理版 & OEM 白牌預載版**：若需要內網氣隙（Air-Gapped）群組原則鎖定、部門簽章 `.loka-kb` 共享知識庫、防篡改合規稽核鏈或 AI PC 硬體出廠白牌預載合作，請參閱 **[COMMERCIAL.md](COMMERCIAL.md)** 或聯繫 [service@tradex-tech.com](mailto:service@tradex-tech.com)。
