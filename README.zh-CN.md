<p align="center">
  <img alt="OpenLoka × Tradex CO., LTD. — 专为普通笔记本打造的本地优先、零遥测桌面 AI 工作室" src="assets/brand/readme-banner.png" width="100%">
</p>

<h1 align="center">OpenLoka</h1>

<p align="center">
  <b>OpenLoka × 跃创科技股份有限公司（Tradex CO., LTD.）</b><br>
  <a href="README.md">繁體中文</a> | <strong>简体中文</strong> | <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/License-Apache--2.0-blue.svg"></a>
  <a href="#快速安装"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg"></a>
  <a href="#系统架构"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg"></a>
</p>

> **专为普通笔记本与个人电脑打造的本地优先、零遥测桌面 AI 运行底座与创作工坊 —— 自动硬件分层与 UMA 全 GPU 直读加速、零显存争抢商用级三轨离线项目知识库 RAG、热插拔 `llama.cpp` 引擎、零 Python 离线 Local Studio 2.0 影像与视频工坊、硬件感知 LMArena 排行榜，并内置统一的 OpenAI + Anthropic 本地 API 网关。**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoka Windows 本地大模型对话工作室（深色／浅色双主题、项目分组侧边栏、Rust 代码高亮与 TTFT 速度指标）" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoka 由 **[跃创科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 开发并开源。**100% 本地运行、零遥测、零硬件指纹上报**，所有模型适配评分均在本机完成。

---

## 界面预览

*以下截图会自动跟随你的 GitHub 浅色／深色外观切换。*

### 模型库与 Pre-Flight 预演（单行对齐版本表）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoka GGUF 模型搜索与 Pre-Flight Fit 下载前预演界面（HuggingFace / ModelScope 分组、量化评级与硬件适配评分）" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 硬件与引擎（对称实时监控与 3 秒跑分）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoka Intel Arc 核显实时显存监控、P-Core 探测与热插拔 llama.cpp 引擎管理界面" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### 本地 API 网关（兼容 OpenAI 与 Anthropic）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoka 本地 OpenAI 与 Anthropic 兼容 API 网关（支持 Cursor、OpenCode、CC Switch、Claude Code 一键复制配置）" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 为什么选择 OpenLoka？

普通笔记本跑本地大模型时，常卡在“显存上限误判、硬盘重复占用、参数难调”。OpenLoka 把这些繁琐工作交给底层自动完成：

| 常见痛点 | 一般本地工具 | OpenLoka |
| :--- | :--- | :--- |
| **核显 / 26B–30B MoE 容易爆显存或变龟速** | 误判 WDDM 共享显存上限，双份 `mmap` 抖动或掉回慢速 `--cpu-moe` | 精准探测 **Intel Arc 核显与 P-Core**，启用 **UMA 全 GPU 直读（`--load-mode none --moe-cache-fit`，Prefill 快 `5.9x`、Decode 快 `+63%`）** 并在超界时三层流式加载 |
| **开本地知识库就把大模型挤出显存、表格被切碎乱编数据** | Embedding/Reranker 抢占 GPU 显存、缺乏表头保留与防幻觉门槛 | **CPU P-Core 零显存争抢双阶段检索精排（`< 150 ms`）**、Excel/PDF 冻结表头母子切片、扫描件自动离线 OCR 与严谨依据防幻觉拒答 |
| **硬盘被多套工具重复塞爆** | Ollama、LM Studio 与其他工具各自存一份模型 | **零拷贝只读接管**本地文件夹与已有 Ollama / LM Studio 模型，绝不重复占空间 |
| **下十几 GB 模型像开盲盒** | 下载完才发现电脑根本跑不动 | **Pre-Flight Fit** 下载前仅读 ≤ 8 MiB 文件头，提前算出精准内存分配与体验评级 |
| **引擎更新总要等主程序发版** | 推理核心绑死在安装包里，无法自行回滚 | **热插拔 `llama.cpp`**，支持 SHA-256 官方一键安装、多版本切换与离线 `.zip` 导入 |
| **修图生图工具分散又依赖云端** | 需要同时装多套工具与 Python 环境，或把照片上传云端 | **Local Studio 2.0** 零 Python 纯本机运行，内置 `sd-server` 常驻加速、去背、消除、扩图、放大与 LLM 双向 GPU 仲裁 |
| **串接 AI 编程工具配置麻烦** | 只支持单一协议，空闲时还一直占着显存 | 内置 **OpenAI + Anthropic 双协议**本地网关，支持请求自动唤醒、空闲卸载与一键复制配置 |

### 核心能力一览

| | |
| :--- | :--- |
| **Auto-Tiering 与极速加速引擎**<br>依硬件分级（`CUDA` / `Vulkan` / `UMA` / `CPU`）、**UMA 全 GPU 直读（`--load-mode none --moe-cache-fit`，`Gemma-4-26B` 实测 Prefill 快 `5.9x` 达 `281.5 t/s`、Decode 快 `+63%` 达 `14.18 t/s`）**、**`NVMe 越级可跑`（80B–120B 稀疏 MoE 三层流式加载）**、长文高精度非对称 **`-ctk q8_0 -ctv iq4_nl`** KV 量化、**4 套 SHA-256 LLM 投机解码加速包（绑定 5 秒实测守门员 `>= 1.15x` 才启用）**、Windows Commit 守护、15 秒 `llama-bench` 校准、`ThinkingBudget` 与 8 GiB NVMe KV 池缓存。 | **商用级三轨零显存争抢离线项目知识库（RAG）**<br>内置 100% `Apache-2.0` 双引擎（`IBM Granite-97M-Multilingual-R2` + `mMARCO-mMiniLMv2-L12` INT8）固定运行于 **CPU P-Core 副通道（主 GPU 模型 `0` 显存驱逐）**；纯 Rust 解析 **PDF 表格与扫描件自动接力离线 `PP-OCRv4`、Excel `.xlsx/.csv` 冻结表头、Word `.docx` 与各语言代码**；自动切换 **Tier 1 全文 KV 直通 / Tier 2 `FTS5+f16` RRF + Cross-Encoder 精排（`< 150 ms`） / Tier 3 内置 4 步 Agentic 跨文档查证**，具备严谨依据防幻觉拒答与母区块表格高亮溯源预览。 |
| **Local Studio 2.0（零 Python 离线影像／视频工坊）**<br>整合文生图／指令改图（`Qwen-Image-2.1`、`FLUX.2 [klein]`、`Z-Image-Turbo`）、**4-Step Lightning LoRA 一键加速包（最高 `6.72×` 提速，6 套 SHA-256 官方包）**、**`TaylorSeer` 高保真 DiT 特征缓存（`30.85 dB` PSNR，`1.44×` 提速）**、**`sd-server` 秒级无损保活取消（`/sdcpp/v1/jobs/<id>/cancel`，取消后 `< 1s` 热机重绘免重载）**、**AI 视频工坊（`Wan 2.2 A14B` UMA 磁盘流式、RIFE ONNX `2x/3x` 补帧与原生 H.264 `.mp4`）**、离线证件照 (P0)、离线 OCR (P1)、人像修复 (P2)、AI 无痕改字 (P3)、`RMBG-1.4`、`LaMa`、`Real-ESRGAN` 与三通道 `ResourceGovernor` 仲裁。 | **联邦模型库、安全防护、双脑评测与 MCP 工作室**<br>内置 LLM／生图／视频三领域 **LMArena 实时排行**与 **Pre-Flight 最佳版本理由**、**Model Trust & Security Shield 五层零遥测防护**（来源信任分级、`chat_template` 注入扫描、ONNX 防穿越、流式 SHA-256 强校验、未信任知识库文档强制外部 MCP 人工批准）、**单机串行多模型对比评测 Arena 与零隐私匿名硬件跑分卡**、**快脑／自动／深脑** 路由、**VLM 看图预热** 与 `4 MiB` 多连接断点下载。 |
| **Harness 等级本地 API 网关**<br>固定 `http://127.0.0.1:11435`，同时兼容 OpenAI 与 Anthropic Messages（完整支持 Tool Calling、Thinking 流式输出与零显存争抢 `openloka/embed` `POST /v1/embeddings`），一键接入 **Cursor、OpenCode、CC Switch、Claude Code、Magpie**。 | **热插拔引擎与 100% 零遥测**<br>解耦 `llama.cpp` / `sd.cpp` / ONNX / Real-ESRGAN（支持一键回滚与 3 秒跑分），本地 SQLite WAL 存储、零硬件指纹上报，并通过 Windows Job Object 确保关闭时无残留进程。 |

---

## 常见问题（FAQ）

<details>
<summary><b>没有 NVIDIA 独立显卡（如 Intel Core Ultra / Arc 核显笔记本）可以顺跑本地大模型吗？</b></summary>

可以。OpenLoka 专为普通笔记本优化，自动识别 Intel Arc WDDM 共享显存上限与 P-Core 性能核，并启用 **UMA 全 GPU 直读（`--load-mode none --moe-cache-fit`）** 与长文非对称 `q8_0 / iq4_nl` KV 量化。32GB 内存的 Intel Arc 140T 笔记本实测不仅能极速运行 8B–14B 模型，更能全 GPU 直读流畅运行 `Gemma-4-26B-A4B`（Prefill `281 tok/s`、Decode `14.18 tok/s`）与 30B+ 稀疏 MoE 模型。
</details>

<details>
<summary><b>项目知识库（RAG）支持哪些文件？检索时会把显卡上的大模型挤掉或乱编数字吗？</b></summary>

完全不会挤占显存。OpenLoka 项目知识库将 `Apache-2.0` 双阶段多语 Embedding 与 Cross-Encoder Reranker 固定运行于 **CPU P-Core 副通道（`+0.0 MiB` GPU 显存占用）**，主 GPU 上的大模型全程热驻留零切换等待；原生纯 Rust 支持 **PDF（含多栏表格与扫描件自动离线 OCR）、Excel（`.xlsx/.xls/.ods/.csv` 冻结表头）、Word（`.docx`）、Markdown 与各语言代码**，并提供“严谨依据模式”——文档中无依据时直接拒答，绝不瞎编数据。
</details>

<details>
<summary><b>已经装了 Ollama 或 LM Studio，使用 OpenLoka 需要重新下载模型吗？</b></summary>

不需要。在“模型库”点击 **扫描本地 + Ollama / LM Studio**，即可直接以**只读、零拷贝**方式索引并启动你原本的模型文件，不会多占用硬盘空间，也不会修改或删除原文件夹内容。
</details>

<details>
<summary><b>如何把 Cursor、Claude Code（CC Switch）或 OpenCode 接到 OpenLoka？</b></summary>

打开“API 接入”分页即可一键复制配置。OpenLoka 同时提供 OpenAI 兼容端点（`http://127.0.0.1:11435/v1`）与 Anthropic Messages 端点（`http://127.0.0.1:11435`），并支持收到请求时自动唤醒模型、空闲自动释放显存。详见 [API 接入指南](guides/API-INTEGRATION.md)。
</details>

<details>
<summary><b>OpenLoka 会上传我的对话内容或电脑硬件信息吗？</b></summary>

绝对不会。OpenLoka 采用 **100% 本地优先、零遥测** 设计，所有对话记录、项目分组与模型适配计算均在本机完成，发往 HuggingFace / ModelScope 的搜索请求也不包含任何硬件信息。
</details>

---

## 快速安装

### Windows 10/11（x64）

前往 **[GitHub Releases](https://github.com/tradex-tech/openloka/releases)** 下载最新版本：

- `OpenLoka_0.5.1_x64-setup.exe`（NSIS 安装包，推荐普通用户）
- `OpenLoka_0.5.1_x64_en-US.msi`（MSI 安装包，适合企业环境部署）

### 三步快速上手

1. 进入 **硬件与引擎** → 点击 **获取官方最新版本** 安装 `llama.cpp`（或导入离线 `.zip`）。
2. 进入 **模型库** → 扫描本地文件夹 / Ollama / LM Studio，或搜索远端 GGUF 并使用 **下载前预演**。
3. 在任意页面点击 **右上角模型状态胶囊** → 选择模型并点击 **一键启动模型**。

---

## 使用指南

- **[快速上手指南（英文）](guides/QUICKSTART.md)** — 引擎安装、零拷贝复用 Ollama / LM Studio、Pre-Flight 预演与项目分组对话整理。
- **[外部工具 API 接入指南（英文）](guides/API-INTEGRATION.md)** — 连接 **Cursor**、**OpenCode**、**CC Switch / Claude Code** 与 **Magpie** 至 `http://127.0.0.1:11435`。
- **[Intel Arc 核显与 MoE 调优指南（英文）](guides/INTEL-ARC-TUNING.md)** — Intel Core Ultra 笔记本优化实战（共享显存覆写、P-Core 双线程与 30B MoE 流畅运行技巧）。

---

## 从源码构建

### 环境要求

- Node.js 22+ 与 `pnpm` 10+
- Rust stable 工具链（Windows 使用 MSVC）
- Visual Studio Build Tools（C++ 桌面开发工作负载）

### 常用命令

```bash
# 安装前端依赖
pnpm install

# 以开发模式启动桌面应用
pnpm tauri dev

# 执行完整前端与 Rust 质量检查
pnpm check:emoji
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# 打包 Windows Release 可执行文件与安装包（.exe / .msi）
pnpm tauri build
```

---

## 系统架构

OpenLoka 采用严格单向依赖的 **三层 Cargo Workspace** 搭配 **Feature-Sliced React 19** 前端：

```text
openloka/
├── crates/
│   ├── openloka-core/      # 纯核心领域逻辑：GGUF 解析、Auto-Tiering 与 UMA 直读规划、三轨项目知识库（rag/）、企业治理契约（commercial/）、加速包与跑分卡 DTO、TS 类型导出（ts-rs）
│   └── openloka-runtime/   # 硬件探测（DXGI/PDH/P-Core）、三通道 ResourceGovernor、双层零复制 AppPaths、可插拔扩展接缝（extensions/）、多知识源混合精排与 .loka-kb 封装（rag/）、Local Studio、Axum 网关、SQLite WAL
├── src-tauri/              # 薄层 Tauri v2 壳层（run_with_context_and_extensions）：IPC 命令、系统托盘常驻、单实例保护、Windows Job Object 进程守护
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next（模块化 core/ipc/、features/chat/rag/ 与 features/studio/，繁中 / 简中 / 英文）
```

---

## 版本路线图

| 版本 | 重点内容 |
| :--- | :--- |
| **v0.1.0 – v0.1.1**（已发布） | Windows x64 Auto-Tiering、热插拔 `llama.cpp`、MoE 混合卸载与 OOM 自愈、零拷贝模型库 ＋ Pre-Flight Fit、双主题 Bento 对话项目分组、OpenAI + Anthropic 本地 API 网关 |
| **v0.2.0 – v0.2.4**（已发布） | **Local Studio 2.0 + 离线证件照 (P0)**（`sd-server` 常驻加速、`/v1/images/edits`、4 步 Lightning LoRA、`RMBG-1.4` 连接池、`LaMa`、`Real-ESRGAN`、单边扩图／指令局部重绘、GPU 双向仲裁）、**极速加速引擎（S1–S3）**（15 秒 `llama-bench` 校准、`--swa-full`、`--slot-save-path`、Windows Commit 守护、推测解码自动配对、快慢双脑 `openloka/auto`/`fast`/`deep`）、**`NVMe 越级可跑`（80B–120B 稀疏 MoE）**、LMArena 实时排行与 `4 MiB` 多连接断点下载器 |
| **v0.2.5 – v0.3.0**（已发布） | **Pro Studio Toolbox P1–P3**（离线 `PP-OCRv4` OCR、`YuNet + GFPGAN v1.4` 人像修复、AI 无痕改字与精修预设）、**AI 视频工坊**（`Wan 2.2 / Wan 2.1` T2V／I2V、LMArena Video 排行与提取帧）、**VLM (`mmproj`) 多模态看图对话**与 **Stdio MCP Client 沙盒** |
| **v0.4.0 – v0.4.3**（已发布） | **Foundation vNext**、**Model Trust & Security Shield**（默认最严格 5 层本机安全防护）、**4-Step Lightning LoRA 一键加速包**（最高 `6.72×` 提速）、**单机串行多模型对比评测 Arena & 零隐私匿名硬件跑分卡**（960px SVG / 2× PNG / Markdown / JSON）与 **实机验证 `Wan 2.2 A14B` UMA 磁盘流式 + 双专家 4 步 LoRA + RIFE ONNX `.mp4`** |
| **v0.5.0**（已发布） | **商用级三轨零显存争抢离线项目知识库 RAG**（100% `Apache-2.0` `Granite-97M-R2 + mMARCO-mMiniLMv2` `CpuPcore` `< 150 ms` 混合精排、PDF 表格 + 扫描件自动离线 OCR、Excel `calamine` 冻结表头、Word `.docx`、Agentic 4 步查证、严谨防幻觉拒答、母区块溯源预览、Gateway `POST /v1/embeddings`）、**UMA 全 GPU 直读突破**（`--load-mode none --moe-cache-fit`，`Gemma-4-26B` Prefill `5.9×`、Decode `+63%`）、**`sd.cpp` `TaylorSeer`（`30.85 dB`）+ 秒级保活中断**、**4 套 SHA-256 LLM 投机加速包 + 5 秒实测守门员**与统一三通道 `ResourceGovernor` 架构清创 |
| **v0.5.1**（已发布） | **精密桌面仪器风升级**：顶部 48px **三通道算力读数器与仪表 Popover**（真实 `GPU / P-Core / NVMe` 遥测、`rag_query`/`rag_ingest` 毫秒记录、KV 前缀缓存统计与原地 `[释放]`）、左对齐 **本机算力工作台清单**（一键加载模型、0 模型 3 步初始化检查清单、运行中精简单行规格条、彻底移除居中星星与营销卡片）与 `1200px` 标题栏响应式间距优化 |
| **v0.6.0**（架构已就绪） | **Open-Core 可插拔治理底座与多知识源架构**：双层零复制 `AppPaths`、底层 `OutboundNetworkGate` 零外连防护、后端强制 `PolicyEngine`（含 MCP 进程管控与 Gateway 防 CSRF）、跨知识源三轨复合键 RAG 与单文件 `.loka-kb` 封装；后续扩展 macOS（Apple Silicon Metal / MLX）与 Linux 正式安装包 |

---

## 贡献与安全报告

- 提交 Issue 或 Pull Request 前，请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。
- 发现安全漏洞请通过私密渠道联系我们，详见 [SECURITY.md](SECURITY.md)。

---

## 版本矩阵：社区开源版 / 企业治理版 / OEM 白牌预装版

OpenLoka 采用 **Open-Core（开源核心 ＋ 商业扩展许可）** 模式，由 **跃创科技股份有限公司（Tradex CO., LTD.）** 开发与维护：

| 功能与许可维度 | **Community 社区开源版**（本仓库） | **Enterprise 企业治理版**（商业许可） | **OEM / AI PC 白牌预装版**（商业许可） |
| :--- | :--- | :--- | :--- |
| **核心本地推理、Local Studio 2.0、个人三轨 RAG 与本地 API 网关** | 完整内置（100% 免费、零遥测） | 完整内置 | 完整内置（可按硬件规格裁剪模块） |
| **离线数字签名授权与内网气隙（Air-Gapped）零外连强制锁定** | — | Ed25519 离线授权 ＋ `HKLM` GPO / Intune MDM 签名策略强制管控 | 支持出厂默认离线策略锁定 |
| **部门共享只读知识包（`.loka-kb`）与 NAS/SMB 本机 SSD 缓存挂载** | 支持个人项目导出 `.loka-kb` | 支持内网 NAS 自动签名挂载、本机 SSD 缓存与个人＋部门跨源混合精排 | 支持出厂预装专属产品／行业知识库 |
| **防篡改 SHA-256 哈希链合规审计日志与 `.zip` 审计导出** | — | `MetadataOnly`（零明文）／`FullContent` 双模式轮替哈希链与验链工具 | 选配 |
| **多账号 `ProgramData` 零复制引擎／模型预装与完全去品牌白牌许可** | 衍生分发须保留 [NOTICE](NOTICE) 归属声明，且不得使用 OpenLoka 商标 | 企业内部部署支持（保留或定制企业标识） | 独立品牌名称、图标、Bundle ID、默认端口与免归属声明的完整白牌商业许可 |
| **适用许可条款** | **[Apache License 2.0](LICENSE)** | **Tradex Commercial Enterprise License** | **Tradex Commercial OEM License** |

若贵公司需要 **OpenLoka Enterprise** 企业内网 POC／正式许可，或硬件厂商／系统集成商需要 **OpenLoka OEM** 预装白牌合作，欢迎直接联系我们：

- **官方网站**：https://www.tradex-tech.com/
- **电子邮箱**：[service@tradex-tech.com](mailto:service@tradex-tech.com)
- **联系电话**：`+886-2-7742-0441`（`02-7742-0441`）

---

## 许可与商标声明

- **社区版开源许可**：本公开仓库内的 **OpenLoka Community Edition** 源代码采用 **[Apache License 2.0](LICENSE)** 许可；版权与衍生作品归属声明要求详见 **[NOTICE](NOTICE)**。
- **商业版专有许可**：**OpenLoka Enterprise Edition** 与 **OpenLoka OEM / White-Label Edition** 的私有商业模块、离线签名管理套件与免除 Apache-2.0 第 4(d) 条 `NOTICE` 归属显示的白牌分发权，属 **跃创科技股份有限公司** 专有商业软件与商业许可范围，不包含于 Apache-2.0 许可之内。
- **商标权保护**：**`OpenLoka`**、**`Tradex`** 与 **`跃创科技`** 的名称、标识、图标与品牌识别属 **跃创科技股份有限公司** 商标权范围，未经事前书面许可，不得用于背书、推广或分发修改后的商业产品。
