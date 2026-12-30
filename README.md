<p align="center">
  <img alt="OpenLoka × Tradex CO., LTD. — 專為一般筆電打造的本地優先、零遙測桌面 AI 工作室" src="assets/brand/readme-banner.png" width="100%">
</p>

<h1 align="center">OpenLoka</h1>

<p align="center">
  <b>OpenLoka × 躍創科技股份有限公司（Tradex CO., LTD.）</b><br>
  <strong>繁體中文</strong> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/License-Apache--2.0-blue.svg"></a>
  <a href="#快速安裝"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg"></a>
  <a href="#系統架構"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg"></a>
</p>

> **專為一般筆電與個人電腦打造的本地優先、零遙測桌面 AI 運行底座與創作工坊 —— 自動硬體分層與 UMA 全 GPU 直讀加速、零顯存爭搶商用級三軌離線專案知識庫 RAG、熱插拔 `llama.cpp` 引擎、零 Python 離線 Local Studio 2.0 影像與影片工坊、硬體感知 LMArena 排行榜，並內建統一的 OpenAI + Anthropic 本地 API 網關。**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoka Windows 本地大模型對話工作室（深色／淺色雙主題、專案群組側邊欄、Rust 程式碼高亮與 TTFT 速度指標）" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoka 由 **[躍創科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 開發並開源。**100% 本地運行、零遙測、零硬體指紋上報**，所有模型適配評估皆於本機完成。

---

## 畫面預覽

*以下截圖會自動跟隨你的 GitHub 淺色／深色外觀切換。*

### 模型庫與 Pre-Flight 預演（單行對齊版本表）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoka GGUF 模型搜尋與 Pre-Flight Fit 下載前預演介面（HuggingFace / ModelScope 分組、量化評級與硬體適配分數）" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 硬體與引擎（對稱即時監控與 3 秒跑分）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoka Intel Arc 核顯即時顯存監控、P-Core 探測與熱插拔 llama.cpp 引擎管理介面" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### 本地 API 網關（相容 OpenAI 與 Anthropic）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoka 本地 OpenAI 與 Anthropic 相容 API 網關（支援 Cursor、OpenCode、CC Switch、Claude Code 一鍵複製配置）" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 為什麼選擇 OpenLoka？

一般筆電跑本地大模型時，常卡在「顯存上限誤判、硬碟重複佔用、參數難調」。OpenLoka 把這些繁瑣工作交給底層自動完成：

| 常見痛點 | 一般本地工具 | OpenLoka |
| :--- | :--- | :--- |
| **核顯 / 26B–30B MoE 容易爆顯存或變龜速** | 誤判 WDDM 共享顯存上限，雙份 `mmap` 抖動或掉回慢速 `--cpu-moe` | 精準偵測 **Intel Arc 核顯與 P-Core**，啟用 **UMA 全 GPU 直讀（`--load-mode none --moe-cache-fit`，Prefill 快 `5.9x`、Decode 快 `+63%`）** 並在超界時三層串流 |
| **開本地知識庫就把大模型擠出顯存、表格被切碎亂編數據** | Embedding/Reranker 搶佔 GPU 顯存、缺乏表頭保留與防幻覺門檻 | **CPU P-Core 零顯存爭搶雙階段檢索精排（`< 150 ms`）**、Excel/PDF 凍結表頭母子切片、掃描件自動離線 OCR 與嚴謹依據防幻覺拒答 |
| **硬碟被多套工具重複塞爆** | Ollama、LM Studio 與其他工具各自存一份模型 | **零拷貝唯讀接管**本機資料夾與既有 Ollama / LM Studio 模型，絕不重複佔空間 |
| **抓十幾 GB 模型像開盲盒** | 下載完才發現電腦根本跑不動 | **Pre-Flight Fit** 下載前僅讀 ≤ 8 MiB 檔頭，提前算出精準記憶體配置與體驗評級 |
| **引擎更新總要等主程式發版** | 推理核心綁死在安裝包裡，無法自行回滾 | **熱插拔 `llama.cpp`**，支援 SHA-256 官方一鍵安裝、多版本切換與離線 `.zip` 匯入 |
| **修圖生圖工具分散又吃雲端** | 得同時裝多套工具與 Python 環境，或將照片上傳雲端 | **Local Studio 2.0** 零 Python 純本機運行，內建 `sd-server` 常駐加速、去背、消除、擴圖、放大與 LLM 雙向 GPU 仲裁 |
| **串接 AI 寫程式工具設定麻煩** | 只支援單一協定，閒置時還一直佔著顯存 | 內建 **OpenAI + Anthropic 雙協定**本地網關，支援請求自動喚醒、閒置卸載與一鍵複製配置 |

### 核心能力一覽

| | |
| :--- | :--- |
| **Auto-Tiering 與極速加速引擎**<br>依硬體分級（`CUDA` / `Vulkan` / `UMA` / `CPU`）、**UMA 全 GPU 直讀（`--load-mode none --moe-cache-fit`，`Gemma-4-26B` 實測 Prefill 快 `5.9x` 達 `281.5 t/s`、Decode 快 `+63%` 達 `14.18 t/s`）**、**`NVMe 越級可跑`（80B–120B 稀疏 MoE 三層串流）**、長文高精度非對稱 **`-ctk q8_0 -ctv iq4_nl`** KV 量化、**4 套 SHA-256 LLM 投機解碼加速包（綁定 5 秒實測守門員 `>= 1.15x` 才啟用）**、Windows Commit 守護、15 秒 `llama-bench` 校準、`ThinkingBudget` 與 8 GiB NVMe KV 池快取。 | **商用級三軌零顯存爭搶離線專案知識庫（RAG）**<br>內建 100% `Apache-2.0` 雙引擎（`IBM Granite-97M-Multilingual-R2` + `mMARCO-mMiniLMv2-L12` INT8）固定運行於 **CPU P-Core 副通道（主 GPU 模型 `0` 顯存驅逐）**；純 Rust 解析 **PDF 表格與掃描件自動接力離線 `PP-OCRv4`、Excel `.xlsx/.csv` 凍結表頭、Word `.docx` 與各語言程式碼**；自動切換 **Tier 1 全文 KV 直通 / Tier 2 `FTS5+f16` RRF + Cross-Encoder 精排（`< 150 ms`） / Tier 3 內建 4 步 Agentic 跨文件查證**，具備嚴謹依據防幻覺拒答與母區塊表格高亮溯源預覽。 |
| **Local Studio 2.0（零 Python 離線影像／影片工坊）**<br>整合文生圖／指令改圖（`Qwen-Image-2.1`、`FLUX.2 [klein]`、`Z-Image-Turbo`）、**4-Step Lightning LoRA 一鍵加速包（最高 `6.72×` 提速，6 套 SHA-256 官方包）**、**`TaylorSeer` 高保真 DiT 特徵快取（`30.85 dB` PSNR，`1.44×` 提速）**、**`sd-server` 秒級無損保活取消（`/sdcpp/v1/jobs/<id>/cancel`，取消後 `< 1s` 熱機重繪免重載）**、**AI 影片工坊（`Wan 2.2 A14B` UMA 磁碟串流、RIFE ONNX `2x/3x` 補幀與原生 H.264 `.mp4`）**、離線證件照 (P0)、離線 OCR (P1)、人像修復 (P2)、AI 無痕改字 (P3)、`RMBG-1.4`、`LaMa`、`Real-ESRGAN` 與三通道 `ResourceGovernor` 仲裁。 | **聯邦模型庫、安全防護、雙腦評測與 MCP 工作室**<br>內建 LLM／生圖／影片三領域 **LMArena 即時排行**與 **Pre-Flight 最佳版本理由**、**Model Trust & Security Shield 五層零遙測防護**（來源信任分級、`chat_template` 注入掃描、ONNX 防穿越、串流 SHA-256 強校驗、未信任知識庫文件強制外部 MCP 人工核准）、**單機串行多模型對比評測 Arena 與零隱私匿名硬體跑分卡**、**快腦／自動／深腦** 路由、**VLM 看圖預熱** 與 `4 MiB` 多連線斷點下載。 |
| **Harness 等級本地 API 網關**<br>固定 `http://127.0.0.1:11435`，同時相容 OpenAI 與 Anthropic Messages（完整支援 Tool Calling、Thinking 串流與零顯存爭搶 `openloka/embed` `POST /v1/embeddings`），一鍵接入 **Cursor、OpenCode、CC Switch、Claude Code、Magpie**。 | **熱插拔引擎與 100% 零遙測**<br>解耦 `llama.cpp` / `sd.cpp` / ONNX / Real-ESRGAN（支援一鍵回滾與 3 秒跑分），本地 SQLite WAL 儲存、零硬體指紋上報，並透過 Windows Job Object 確保關閉時無殘留進程。 |

---

## 常見問題（FAQ）

<details>
<summary><b>沒有 NVIDIA 獨立顯卡（例如 Intel Core Ultra / Arc 核顯筆電）可以順跑本地大模型嗎？</b></summary>

可以。OpenLoka 專為一般筆電優化，會自動識別 Intel Arc WDDM 共享顯存上限與 P-Core 效能核，並啟用 **UMA 全 GPU 直讀（`--load-mode none --moe-cache-fit`）** 與長文非對稱 `q8_0 / iq4_nl` KV 量化。32GB 記憶體的 Intel Arc 140T 筆電實測不僅能極速運行 8B–14B 模型，更能全 GPU 直讀流暢運行 `Gemma-4-26B-A4B`（Prefill `281 tok/s`、Decode `14.18 tok/s`）與 30B+ 稀疏 MoE 模型。
</details>

<details>
<summary><b>專案知識庫（RAG）支援哪些檔案？檢索時會把顯卡上的大模型擠掉或亂編數字嗎？</b></summary>

完全不會擠佔顯存。OpenLoka 專案知識庫將 `Apache-2.0` 雙階段多語 Embedding 與 Cross-Encoder Reranker 固定運行於 **CPU P-Core 副通道（`+0.0 MiB` GPU 顯存佔用）**，主 GPU 上的大模型全程熱駐留零切換等待；原生純 Rust 支援 **PDF（含多欄表格與掃描件自動離線 OCR）、Excel（`.xlsx/.xls/.ods/.csv` 凍結表頭）、Word（`.docx`）、Markdown 與各語言程式碼**，並提供「嚴謹依據模式」——文件中無依據時直接拒答，絕不瞎編數據。
</details>

<details>
<summary><b>已經裝了 Ollama 或 LM Studio，使用 OpenLoka 需要重新下載模型嗎？</b></summary>

不需要。在「模型庫」點擊 **掃描本機 + Ollama / LM Studio**，即可直接以**唯讀、零拷貝**方式索引並啟動你原本的模型檔案，不會多佔用硬碟空間，也不會修改或刪除原資料夾內容。
</details>

<details>
<summary><b>如何把 Cursor、Claude Code（CC Switch）或 OpenCode 接到 OpenLoka？</b></summary>

開啟「API 接入」分頁即可一鍵複製設定。OpenLoka 同時提供 OpenAI 相容端點（`http://127.0.0.1:11435/v1`）與 Anthropic Messages 端點（`http://127.0.0.1:11435`），並支援收到請求時自動喚醒模型、閒置自動釋放顯存。詳見 [API 接入教學](guides/API-INTEGRATION.md)。
</details>

<details>
<summary><b>OpenLoka 會上傳我的對話內容或電腦硬體資訊嗎？</b></summary>

絕對不會。OpenLoka 採 **100% 本地優先、零遙測** 設計，所有對話紀錄、專案群組與模型適配計算皆在本機完成，發往 HuggingFace / ModelScope 的搜尋請求也不包含任何硬體資訊。
</details>

---

## 快速安裝

### Windows 10/11（x64）

前往 **[GitHub Releases](https://github.com/tradex-tech/openloka/releases)** 下載最新版本：

- `OpenLoka_0.5.1_x64-setup.exe`（NSIS 安裝檔，推薦一般使用者）
- `OpenLoka_0.5.1_x64_en-US.msi`（MSI 安裝檔，適合企業環境部署）

### 三步驟快速上手

1. 進入 **硬體與引擎** → 點擊 **取得官方最新版本** 安裝 `llama.cpp`（或匯入離線 `.zip`）。
2. 進入 **模型庫** → 掃描本機資料夾 / Ollama / LM Studio，或搜尋遠端 GGUF 並使用 **下載前預演**。
3. 在任何頁面點擊 **右上角模型狀態膠囊** → 選擇模型並按下 **一鍵啟動模型**。

---

## 使用教學

- **[快速上手指南（英文）](guides/QUICKSTART.md)** — 引擎安裝、零拷貝複用 Ollama / LM Studio、Pre-Flight 預演與專案群組對話整理。
- **[外部工具 API 接入教學（英文）](guides/API-INTEGRATION.md)** — 連接 **Cursor**、**OpenCode**、**CC Switch / Claude Code** 與 **Magpie** 至 `http://127.0.0.1:11435`。
- **[Intel Arc 核顯與 MoE 調校指南（英文）](guides/INTEL-ARC-TUNING.md)** — Intel Core Ultra 筆電最佳化實戰（共享顯存覆寫、P-Core 雙執行緒與 30B MoE 順跑技巧）。

---

## 從原始碼建置

### 環境需求

- Node.js 22+ 與 `pnpm` 10+
- Rust stable 工具鏈（Windows 使用 MSVC）
- Visual Studio Build Tools（C++ 桌面開發工作負載）

### 常用指令

```bash
# 安裝前端相依套件
pnpm install

# 以開發模式啟動桌面應用
pnpm tauri dev

# 執行完整前端與 Rust 品質檢查
pnpm check:emoji
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# 打包 Windows Release 執行檔與安裝包（.exe / .msi）
pnpm tauri build
```

---

## 系統架構

OpenLoka 採用嚴格單向依賴的 **三層 Cargo Workspace** 搭配 **Feature-Sliced React 19** 前端：

```text
openloka/
├── crates/
│   ├── openloka-core/      # 純核心領域邏輯：GGUF 解析、Auto-Tiering 與 UMA 直讀規劃、三軌專案知識庫（rag/）、企業治理契約（commercial/）、加速包與跑分卡 DTO、TS 型別匯出（ts-rs）
│   └── openloka-runtime/   # 硬體探測（DXGI/PDH/P-Core）、三通道 ResourceGovernor、雙層零複製 AppPaths、可插拔擴充接縫（extensions/）、多知識源混合精排與 .loka-kb 封裝（rag/）、Local Studio、Axum 網關、SQLite WAL
├── src-tauri/              # 薄層 Tauri v2 殼層（run_with_context_and_extensions）：IPC 指令、系統匣常駐、單實例保護、Windows Job Object 進程守護
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next（模組化 core/ipc/、features/chat/rag/ 與 features/studio/，繁中 / 簡中 / 英文）
```

---

## 版本路線圖

| 版本 | 重點項目 |
| :--- | :--- |
| **v0.1.0 – v0.1.1**（已發布） | Windows x64 Auto-Tiering、熱插拔 `llama.cpp`、MoE 混合卸載與 OOM 自癒、零拷貝模型庫 ＋ Pre-Flight Fit、雙主題 Bento 對話專案群組、OpenAI + Anthropic 本地 API 網關 |
| **v0.2.0 – v0.2.4**（已發布） | **Local Studio 2.0 + 離線證件照 (P0)**（`sd-server` 常駐加速、`/v1/images/edits`、4 步 Lightning LoRA、`RMBG-1.4` 連線池、`LaMa`、`Real-ESRGAN`、單邊擴圖／指令局部重繪、GPU 雙向仲裁）、**極速加速引擎（S1–S3）**（15 秒 `llama-bench` 校準、`--swa-full`、`--slot-save-path`、Windows Commit 守護、推測解碼自動配對、快慢雙腦 `openloka/auto`/`fast`/`deep`）、**`NVMe 越級可跑`（80B–120B 稀疏 MoE）**、LMArena 即時排行與 `4 MiB` 多連線斷點下載器 |
| **v0.2.5 – v0.3.0**（已發布） | **Pro Studio Toolbox P1–P3**（離線 `PP-OCRv4` OCR、`YuNet + GFPGAN v1.4` 人像修復、AI 無痕改字與精修預設）、**AI 影片工坊**（`Wan 2.2 / Wan 2.1` T2V／I2V、LMArena Video 排行與影格擷取）、**VLM (`mmproj`) 多模態看圖對話**與 **Stdio MCP Client 沙盒** |
| **v0.4.0 – v0.4.3**（已發布） | **Foundation vNext**、**Model Trust & Security Shield**（預設最嚴格 5 層本機安全防護）、**4-Step Lightning LoRA 一鍵加速包**（最高 `6.72×` 提速）、**單機串行多模型對比評測 Arena & 零隱私匿名硬體跑分卡**（960px SVG / 2× PNG / Markdown / JSON）與 **實機驗證 `Wan 2.2 A14B` UMA 磁碟串流 + 雙專家 4 步 LoRA + RIFE ONNX `.mp4`** |
| **v0.5.0**（已發布） | **商用級三軌零顯存爭搶離線專案知識庫 RAG**（100% `Apache-2.0` `Granite-97M-R2 + mMARCO-mMiniLMv2` `CpuPcore` `< 150 ms` 混合精排、PDF 表格 + 掃描件自動離線 OCR、Excel `calamine` 凍結表頭、Word `.docx`、Agentic 4 步查證、嚴謹防幻覺拒答、母區塊溯源預覽、Gateway `POST /v1/embeddings`）、**UMA 全 GPU 直讀突破**（`--load-mode none --moe-cache-fit`，`Gemma-4-26B` Prefill `5.9×`、Decode `+63%`）、**`sd.cpp` `TaylorSeer`（`30.85 dB`）+ 秒級保活中斷**、**4 套 SHA-256 LLM 投機加速包 + 5 秒實測守門員**與統一三通道 `ResourceGovernor` 架構清創 |
| **v0.5.1**（已發布） | **精密桌面儀器風升級**：頂部 48px **三通道算力讀數器與儀表 Popover**（真實 `GPU / P-Core / NVMe` 遙測、`rag_query`/`rag_ingest` 毫秒紀錄、KV 前綴快取統計與原地 `[釋放]`）、左對齊 **本機算力工作台清單**（一鍵載入模型、0 模型 3 步初始化檢查清單、運行中精簡單行規格條、徹底移除置中星星與廣告大卡片）與 `1200px` 標題列響應式間距優化 |
| **v0.6.0**（架構已就緒） | **Open-Core 可插拔治理底座與多知識源架構**：雙層零複製 `AppPaths`、底層 `OutboundNetworkGate` 零外連防護、後端強制 `PolicyEngine`（含 MCP 進程管控與 Gateway 防 CSRF）、跨知識源三軌複合鍵 RAG 與單檔 `.loka-kb` 封裝；後續擴展 macOS（Apple Silicon Metal / MLX）與 Linux 正式安裝包 |

---

## 貢獻與資安回報

- 提交 Issue 或 Pull Request 前，請先閱讀 [CONTRIBUTING.md](CONTRIBUTING.md)。
- 發現安全性漏洞請透過私密管道聯繫我們，詳見 [SECURITY.md](SECURITY.md)。

---

## 版本矩陣：社群開源版 / 企業治理版 / OEM 白牌預載版

OpenLoka 採用 **Open-Core（開源核心 ＋ 商業擴充授權）** 模式，由 **躍創科技股份有限公司（Tradex CO., LTD.）** 開發與維護：

| 功能與授權維度 | **Community 社群開源版**（本倉庫） | **Enterprise 企業治理版**（商業授權） | **OEM / AI PC 白牌預載版**（商業授權） |
| :--- | :--- | :--- | :--- |
| **核心本地推理、Local Studio 2.0、個人三軌 RAG 與本地 API 網關** | 完整內建（100% 免費、零遙測） | 完整內建 | 完整內建（可依硬體規格裁切模組） |
| **離線數位簽章授權與內網氣隙（Air-Gapped）零外連強制鎖定** | — | Ed25519 離線授權 ＋ `HKLM` GPO / Intune MDM 簽章策略強制管控 | 支援出廠預設離線策略鎖定 |
| **部門共享唯讀知識包（`.loka-kb`）與 NAS/SMB 本機 SSD 快取掛載** | 支援個人專案匯出 `.loka-kb` | 支援內網 NAS 自動簽章掛載、本機 SSD 快取與個人＋部門跨源混合精排 | 支援出廠預載專屬產品／行業知識庫 |
| **防篡改 SHA-256 雜湊鏈合規稽核日誌與 `.zip` 稽核匯出** | — | `MetadataOnly`（零明文）／`FullContent` 雙模式輪替雜湊鏈與驗鏈工具 | 選配 |
| **多帳號 `ProgramData` 零複製引擎／模型預載與完全去品牌白牌授權** | 衍生散佈須保留 [NOTICE](NOTICE) 歸屬聲明，且不得使用 OpenLoka 商標 | 企業內部部署支援（保留或客製企業識別） | 獨立品牌名稱、圖示、Bundle ID、預設埠與免歸屬聲明之完整白牌商業授權 |
| **適用授權條款** | **[Apache License 2.0](LICENSE)** | **Tradex Commercial Enterprise License** | **Tradex Commercial OEM License** |

若貴公司需要 **OpenLoka Enterprise** 企業內網 POC／正式授權，或硬體廠商／系統整合商需要 **OpenLoka OEM** 預載白牌合作，歡迎直接聯繫我們：

- **官方網站**：https://www.tradex-tech.com/
- **電子信箱**：[service@tradex-tech.com](mailto:service@tradex-tech.com)
- **聯絡電話**：`02-7742-0441`（`+886-2-7742-0441`）

---

## 授權與商標聲明

- **社群版開源授權**：本公開倉庫內之 **OpenLoka Community Edition** 原始碼採用 **[Apache License 2.0](LICENSE)** 授權；版權與衍生作品歸屬聲明要求詳見 **[NOTICE](NOTICE)**。
- **商業版專有授權**：**OpenLoka Enterprise Edition** 與 **OpenLoka OEM / White-Label Edition** 之私有商業模組、離線簽章管理套件與免除 Apache-2.0 第 4(d) 條 `NOTICE` 歸屬顯示之白牌散佈權，屬 **躍創科技股份有限公司** 專有商業軟體與商業授權範圍，不包含於 Apache-2.0 授權之內。
- **商標權保護**：**`OpenLoka`**、**`Tradex`** 與 **`躍創科技`** 之名稱、標誌、圖示與品牌識別屬 **躍創科技股份有限公司** 商標權範圍，未經事前書面許可，不得用於背書、推廣或散佈修改後之商業產品。
