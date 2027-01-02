<p align="center">
  <img alt="OpenLoka — 专为普通笔记本打造的零 Python、本地优先桌面 AI 工作室" src="assets/brand/readme-banner.png" width="100%">
</p>

<h1 align="center">OpenLoka</h1>

<p align="center">
  <b>专为普通笔记本打造的零 Python、纯 Rust 本地 AI 桌面工作室。</b><br>
  100% 离线运行大模型对话、多模态看图、生图／视频创作与项目知识库 —— 免账号、零遥测、免折腾参数。
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-TW.md">繁體中文</a> | <strong>简体中文</strong>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/License-AGPL--3.0-blue.svg"></a>
  <a href="https://github.com/tradex-tech/openloka/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/tradex-tech/openloka?color=0078D6&label=Release"></a>
  <a href="#立即开始"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6.svg"></a>
  <a href="#系统架构"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Rust%20%7C%20Tauri%20v2%20%7C%20React%2019-orange.svg"></a>
</p>

<p align="center">
  <a href="#立即开始">立即下载</a> •
  <a href="#核心特色">核心特色</a> •
  <a href="#为什么选择-openloka">为什么选 OpenLoka</a> •
  <a href="#界面预览">界面预览</a> •
  <a href="#常见问题faq">常见问题</a> •
  <a href="#使用指南">使用指南</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoka 本地大模型对话工作室（项目分组、代码高亮与 GPU/P-Core/NVMe 实时算力读数）" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

## 立即开始

下载原生 OpenLoka 安装包（约 10 MB，纯 Rust 单一运行底座 —— **完全不需要安装 Python、`uv` 或 Conda 环境**）：

| 操作系统 | 安装包类型 | 下载链接 |
| :--- | :--- | :--- |
| **Windows 10 / 11 (x64)** | 标准安装包（`.exe`，推荐普通用户） | **[下载最新正式版](https://github.com/tradex-tech/openloka/releases/latest)** |
| **Windows 10 / 11 (x64)** | 企业部署安装包（`.msi`） | **[下载最新正式版](https://github.com/tradex-tech/openloka/releases/latest)** |

> 电脑里已经装过 **Ollama** 或 **LM Studio**？打开“**模型库 → 扫描本地 + Ollama / LM Studio**”，就能以**只读、零拷贝**方式直接启动已有 GGUF 模型，不重复占用任何硬盘空间。

---

## 核心特色

OpenLoka **100% 在本机运行**，全面支持 **NVIDIA CUDA、Intel Arc / AMD Vulkan、UMA 集成核显与 CPU**，让普通 16–32 GB 内存的笔记本也能开箱流畅使用。

- **主流开源模型开箱即跑**：原生支持最新 GGUF 与多模态／扩散模型 —— **Qwen4**（支持大体积逐层词表 SSD 按需延迟加载）、**Gemma 4**、**DeepSeek**、**Qwen3 / Qwen3-VL**、**Llama 3.3**、**Qwen-Image-2.1**、**FLUX.2 [klein]**、**Z-Image-Turbo** 与 **Wan 2.2** 视频生成。
- **专为普通笔记本与核显深度调校**：自动识别 Intel Arc WDDM 共享显存与 CPU P-Core 性能核，开启 **UMA 全 GPU 直读**（32 GB Intel Arc 笔记本实测 `Gemma-4-26B` Prefill 达 `281 tok/s`、Decode 达 `14.18 tok/s`），并支持 80B–120B 稀疏 MoE 三层流式越级运行。
- **下载前预演（Pre-Flight Fit）与无感自动加速**：下载 20+ GB 大模型前，仅读取 `<= 8 MiB` 远程文件头即可精准试算本机内存分配与流畅度评级；下载模型时**自动配对并捆绑官方校验的投机解码草稿模型或 4 步 Lightning LoRA 加速包**（生图最高提速 `6.7x`，并由 5 秒实测守门员把关），普通用户完全不必自己研究加速参数。
- **零显存争抢离线项目知识库（RAG）**：多语种 Embedding 与 Cross-Encoder 精排引擎固定运行于 **CPU P-Core 副通道（`+0.0 MiB` GPU 显存占用，检索 `< 150 ms`）**，绝不把显卡上的大模型挤出内存；纯 Rust 解析 **PDF 表格、扫描件离线 OCR、冻结表头 Excel `.xlsx/.csv`、Word `.docx`、Markdown 与代码**，并支持“严谨依据模式”防幻觉拒答。
- **Local Studio 2.0（零 Python 影像、视频与日常工具箱）**：整合文生图、指令改图、秒级无损热机取消、`Wan 2.2` AI 视频工坊（含 RIFE 补帧与原生 `.mp4` 输出），并内置离线**证件照制作、离线 OCR、人像修复、AI 无痕改字、智能抠图、物体消除与 Real-ESRGAN 无损放大**。
- **系统安全与模型特性清晰解耦**：内置 5 层零遥测本机安全盾（Git LFS SHA-256 强校验、GGUF 文件头与 `chat_template` 注入审计、ONNX 防路径穿越、MCP 本地工具强制人工批准），精准拦截仿冒账号与 `.exe` 等真实系统威胁；同时对 `Uncensored` / `Abliterated` 等**无限制版**模型保持完全中立，以独立特性徽章清晰标示、正常一键下载。
- **OpenAI + Anthropic 双协议本地 API 网关**：在 `http://127.0.0.1:11435` 同时提供 OpenAI（`/v1`）与 Anthropic Messages 接口（支持 Tool Calling、Thinking 流式输出、请求自动唤醒与空闲释放显存），几秒内接上 **Cursor、Claude Code、OpenCode、Codex 与 Magpie**。

---

## 为什么选择 OpenLoka？

| 普通用户的真实痛点 | 常见本地 AI 工具 | OpenLoka |
| :--- | :--- | :--- |
| **环境安装繁琐、Python 依赖常报错** | 启动需拉取数 GB Python / `uv` / wheel，易被杀软拦截或版本冲突 | **纯 Rust 原生桌面应用** —— 零 Python、秒开即用、干净不残留 |
| **核显笔记本跑 26B–30B 模型容易闪退或极慢** | 误判 Windows 共享显存上限，或被迫退回慢速纯 CPU 模式 | **UMA 全 GPU 直读**（Intel Arc 预填充快 `5.9x`）＋ 大词表 SSD 按需读取 ＋ 三层 MoE 流式卸载 |
| **下几十 GB 模型像开盲盒** | 等半小时下载完，启动那一刻才发现内存不够 | **Pre-Flight Fit** 下载前仅读 `<= 8 MiB` 文件头，提前算出适配评分与显存分配 |
| **看不懂各种量化与加速插件怎么配** | 需要自己找对应的草稿模型或 LoRA 并手动调步数与参数 | **自动捆绑配对加速** ＋ 5 秒实测守门员 ＋ 硬件感知 LMArena 排行榜 |
| **一开知识库就把大模型挤出显存、表格乱编数字** | 检索模型抢占 GPU 显存；表格切碎丢失表头导致瞎编数据 | **CPU P-Core 零显存争抢 RAG（`< 150 ms`）**、Excel/PDF 冻结表头、离线 OCR 与防幻觉拒答 |
| **多套工具重复存模型塞爆硬盘** | 每个软件各自维护独立模型目录 | **零拷贝只读接管**本机已有 Ollama、LM Studio 与自定义模型文件夹 |
| **强制绑定账号与后台遥测上传** | 要求登录云端账号，或在后台悄悄回传使用数据 | **免账号、100% 离线零遥测**，采用 **[AGPL-3.0](LICENSE)** 开源（另提供 [企业／OEM 商业双重授权](COMMERCIAL.md)） |

---

## 界面预览

*所有截图均会自动跟随你的 GitHub 浅色／深色外观切换。*

### 模型库、LMArena 实时排行与 Pre-Flight 预演
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoka GGUF 模型搜索、LMArena 排行榜与 Pre-Flight Fit 下载前预演界面" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 实时硬件算力监控与热插拔引擎管理
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoka GPU、P-Core 与 NVMe 实时监控及热插拔 llama.cpp 引擎管理界面" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### OpenAI + Anthropic 双协议本地 API 网关
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoka 本地 OpenAI 与 Anthropic 兼容 API 网关（支持 Cursor、Claude Code、OpenCode 一键接入）" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 常见问题（FAQ）

<details>
<summary><b>没有 NVIDIA 独立显卡（例如 Intel Core Ultra / Arc 核显轻薄本）也能顺跑吗？</b></summary>

可以。OpenLoka 专为日常核显与混合架构笔记本打造，自动识别 Intel Arc WDDM 共享显存与 P-Core 性能核，并启用 UMA 全 GPU 直读与非对称长文 KV 量化。32 GB 内存的 Intel Arc 140T 笔记本不仅能极速运行 8B–14B 模型，也能全 GPU 流畅运行 `Gemma-4-26B-A4B`（Prefill `281 tok/s`、Decode `14.18 tok/s`）及 30B+ 稀疏 MoE 模型。
</details>

<details>
<summary><b>项目知识库（RAG）支持哪些文件？检索时会把显卡上的大模型挤掉或乱编数字吗？</b></summary>

完全不占用 GPU 显存。OpenLoka 将多语种 Embedding 与 Cross-Encoder Reranker 固定在 CPU P-Core 运行（`+0.0 MiB` GPU 显存），主模型全程在 GPU 保持热驻留；纯 Rust 原生支持 PDF（含多栏表格与扫描件自动离线 OCR）、Excel（`.xlsx/.xls/.ods/.csv` 冻结表头）、Word（`.docx`）、Markdown 与各语言代码，开启“严谨依据模式”后无依据直接拒答，不瞎编数据。
</details>

<details>
<summary><b>如何把 Cursor、Claude Code 或 OpenCode 接到 OpenLoka？</b></summary>

打开“API 接入”分页复制现成配置即可。OpenLoka 同时提供 OpenAI 兼容端点（`http://127.0.0.1:11435/v1`）与 Anthropic Messages 端点（`http://127.0.0.1:11435`），并支持收到请求自动唤醒模型、空闲自动释放显存。详见 [API 接入指南](guides/API-INTEGRATION.md)。
</details>

<details>
<summary><b>OpenLoka 会上传我的对话、文档或电脑硬件配置吗？</b></summary>

绝对不会。OpenLoka 采用 **100% 本地优先、零遥测** 设计，所有对话、知识库文档、创作素材与硬件适配计算均在本机完成，发往 HuggingFace / ModelScope 的模型搜索请求也不携带任何硬件指纹。
</details>

---

## 使用指南

- **[快速上手指南（英文）](guides/QUICKSTART.md)** — 首次启动、零拷贝复用 Ollama / LM Studio 模型、Pre-Flight 预演与项目分组整理。
- **[外部工具 API 接入指南（英文）](guides/API-INTEGRATION.md)** — 将 **Cursor**、**Claude Code (CC Switch)**、**OpenCode** 与 **Magpie** 接入 `http://127.0.0.1:11435`。
- **[Intel Arc 核显与 MoE 调校指南（英文）](guides/INTEL-ARC-TUNING.md)** — Intel Core Ultra 笔记本优化实战（共享显存设置、P-Core 线程与 30B+ MoE 顺跑技巧）。

---

## 从源码构建

**环境要求**：Node.js 22+、`pnpm` 10+、Rust stable 工具链（Windows MSVC）与 Visual Studio C++ Build Tools。

```bash
pnpm install

# 启动开发模式桌面应用
pnpm tauri dev

# 执行前端与 Rust 完整质量检查
pnpm check:emoji
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# 打包正式版 Windows 可执行文件与安装包（.exe / .msi）
pnpm tauri build
```

---

## 系统架构

OpenLoka 采用单向依赖的 **三层 Cargo Workspace** 搭配 **Feature-Sliced React 19** 前端（完整版本演进记录请见 [CHANGELOG.md](CHANGELOG.md)）：

```text
openloka/
├── crates/
│   ├── openloka-core/      # 纯核心领域逻辑（零 I/O）：GGUF v2 解析、Auto-Tiering 与 UMA 规划器、三轨 RAG 契约、安全与 ModelTrait 分类器、TS 类型生成（ts-rs）
│   └── openloka-runtime/   # 硬件探测（DXGI/PDH/P-Core）、三通道 ResourceGovernor、热插拔引擎、Local Studio 2.0、混合精排 RAG 与 .loka-kb、Axum 网关、SQLite WAL
├── src-tauri/              # 薄层 Tauri v2 桌面壳层：IPC 命令、系统托盘常驻、单实例保护、Windows Job Object 进程生命周期守护
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next（en-US / zh-TW / zh-CN）
```

---

## 贡献、安全与企业／OEM 商业授权

- **参与贡献与安全汇报**：提交 Pull Request 前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)；若发现安全漏洞请按 [SECURITY.md](SECURITY.md) 私密通报。
- **开源与双重授权**：OpenLoka 由 **[跃创科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 开发维护，Community 社区版采用 **[GNU AGPL v3.0 (`AGPL-3.0-only`)](LICENSE)** 开源协议，并提供 **[企业与 OEM 商业双重授权](COMMERCIAL.md)**；品牌使用与禁止冒名转售规范请见 **[TRADEMARK.md](TRADEMARK.md)**。
- **Enterprise 企业治理版 & OEM 白牌预装版**：若需要内网气隙（Air-Gapped）组策略锁定、部门签名 `.loka-kb` 共享知识库、防篡改合规审计链或 AI PC 硬件出厂白牌预装合作，请参阅 **[COMMERCIAL.md](COMMERCIAL.md)** 或联系 [service@tradex-tech.com](mailto:service@tradex-tech.com)。
