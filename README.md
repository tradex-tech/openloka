<p align="center">
  <img alt="OpenLoka — Zero-Python, Local-First Desktop AI Studio for Everyday Laptops" src="assets/brand/readme-banner.png" width="100%">
</p>

<h1 align="center">OpenLoka</h1>

<p align="center">
  <b>The zero-Python, pure-Rust desktop AI studio built for everyday laptops.</b><br>
  Run LLMs, Vision, Image/Video & offline RAG locally — zero accounts, zero telemetry, zero CLI guesswork.
</p>

<p align="center">
  <strong>English</strong> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/License-AGPL--3.0-blue.svg"></a>
  <a href="https://github.com/tradex-tech/openloka/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/tradex-tech/openloka?color=0078D6&label=Release"></a>
  <a href="#get-started"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6.svg"></a>
  <a href="#architecture"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Rust%20%7C%20Tauri%20v2%20%7C%20React%2019-orange.svg"></a>
</p>

<p align="center">
  <a href="#get-started">Download</a> •
  <a href="#features">Features</a> •
  <a href="#why-openloka">Why OpenLoka</a> •
  <a href="#screenshots">Screenshots</a> •
  <a href="#faq">FAQ</a> •
  <a href="#user-guides">Guides</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoka local AI desktop studio showing project folders, code highlighting, and live GPU/P-Core/NVMe telemetry" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

## Get Started

Download the native OpenLoka installer (~10 MB, single pure-Rust runtime — **no Python, `uv`, or Conda environment required**):

| Platform | Package | Link |
| :--- | :--- | :--- |
| **Windows 10 / 11 (x64)** | Standard Installer (`.exe`, Recommended) | **[Download Latest Release](https://github.com/tradex-tech/openloka/releases/latest)** |
| **Windows 10 / 11 (x64)** | Enterprise Installer (`.msi`) | **[Download Latest Release](https://github.com/tradex-tech/openloka/releases/latest)** |

> Already have **Ollama** or **LM Studio** installed? Open **Models → Scan Local + Ollama / LM Studio** to run your existing GGUF files in **read-only, zero-copy** mode without re-downloading a single byte.

---

## Features

OpenLoka runs **100% locally** across **NVIDIA CUDA, Intel Arc / AMD Vulkan, UMA integrated GPUs, and CPUs** — engineered so regular 16–32 GB laptops perform smoothly out of the box.

- **Broad Open-Weight Model Support**: Run the latest GGUF and diffusion models out of the box — **Qwen4** (including lazy SSD streaming for large per-layer lookup tables), **Gemma 4**, **DeepSeek**, **Qwen3 / Qwen3-VL**, **Llama 3.3**, **Qwen-Image-2.1**, **FLUX.2 [klein]**, **Z-Image-Turbo**, and **Wan 2.2** video.
- **Tuned for Everyday Laptops & iGPUs**: Automatic hardware tiering detects Intel Arc WDDM shared memory and CPU P-Cores — unlocking **UMA Full-GPU Direct** (`281 tok/s` prefill & `14.18 tok/s` decode on `Gemma-4-26B` on a 32 GB Intel Arc laptop) and 3-tier NVMe streaming for 80B–120B sparse MoE models.
- **Pre-Flight Fit & Automatic Acceleration**: Preview exact VRAM/RAM fit by inspecting remote GGUF headers in `<= 8 MiB` *before* downloading 20+ GB. Verified speculative drafters and 4-step Lightning LoRAs (up to `6.7x` faster image generation) are **paired and bundled automatically** — guarded by a 5-second empirical speedup check so beginners never wrestle with manual settings.
- **Zero-VRAM-Contention Offline Project RAG**: Multilingual Embedding and Cross-Encoder Reranker run strictly on **CPU P-Cores (`+0.0 MiB` GPU VRAM, `< 150 ms`)** so your loaded GPU LLM is never evicted. Pure-Rust parsers handle **PDF tables, scanned PDFs (offline OCR), header-preserving Excel `.xlsx/.csv`, Word `.docx`, Markdown, and code** with Strict Grounding anti-hallucination abstention.
- **Local Studio 2.0 (Zero-Python Image, Video & Daily Tools)**: Text-to-image, instruction image editing, sub-second hot cancellation, `Wan 2.2` AI video with RIFE frame interpolation, plus built-in offline **ID Photo Studio, OCR, Face Restore, Seamless Text Replace, Background Cutout, Object Erase, and Real-ESRGAN Upscale**.
- **Clear Security Shield (Without Content Censorship)**: 5-layer local static defense (Git LFS SHA-256 verification, GGUF header & `chat_template` injection audit, ONNX traversal guards, and explicit human approval for MCP tool calls) protects your machine from supply-chain attacks while keeping content variants (such as `Uncensored` / `Abliterated` models) neutral, clearly badged, and freely downloadable.
- **OpenAI + Anthropic Local API Gateway**: Serves both OpenAI (`/v1`) and Anthropic Messages on `http://127.0.0.1:11435` with tool calling, thinking streams, Auto-Wake, and idle VRAM release — connect **Cursor, Claude Code, OpenCode, Codex, or Magpie** in seconds.

---

## Why OpenLoka?

| Everyday Pain Point | Typical Local AI Apps | OpenLoka |
| :--- | :--- | :--- |
| **Heavy setup & Python dependency errors** | Multi-GB Python / `uv` / wheel bootstrap that often breaks on Windows | **Pure-Rust native executable** — zero Python, instant cold start, clean uninstall |
| **iGPU / 26B–30B MoE crashes or crawls** | Misreads Windows shared GPU memory or falls back to slow CPU-only mode | **UMA Full-GPU Direct** (`5.9x` faster prefill on Intel Arc) + lazy SSD table streaming + 3-tier MoE offload |
| **Downloading 20+ GB models blindly** | You only discover an OOM crash after waiting half an hour to download | **Pre-Flight Fit** reads `<= 8 MiB` remote headers to score exact memory fit before download |
| **Confusing acceleration & quantization options** | Users must manually hunt for compatible draft models or Lightning LoRAs | **Auto-bundled accelerators** with empirical speedup gating + hardware-ranked LMArena board |
| **Local RAG evicts your LLM & mangles spreadsheets** | Embedding models steal GPU VRAM; broken table headers cause hallucinated numbers | **CPU P-Core zero-VRAM RAG (`< 150 ms`)**, frozen Excel/PDF headers, offline OCR & Strict Grounding |
| **Duplicate models eating 100+ GB of disk** | Every tool keeps its own isolated model folder | **Zero-copy read-only reuse** of existing Ollama, LM Studio, and custom local folders |
| **Forced cloud accounts & background telemetry** | Requires sign-in or phones home usage/prompt analytics | **Zero accounts, 100% offline zero telemetry**, open-source **[AGPL-3.0](LICENSE)** (+ [Commercial OEM/Enterprise licenses](COMMERCIAL.md)) |

---

## Screenshots

*Screenshots adapt automatically to your GitHub Light / Dark theme.*

### Model Hub, LMArena Rankings & Pre-Flight Fit
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoka GGUF model search, LMArena rankings, and Pre-Flight Fit preview" src="assets/screenshots/models-light.png" width="100%">
</picture>

### Live Hardware Telemetry & Hot-Pluggable Engines
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoka live GPU, P-Core, and NVMe monitoring with hot-pluggable llama.cpp engine management" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### Dual-Protocol Local API Gateway (OpenAI + Anthropic)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoka local OpenAI and Anthropic compatible API gateway for Cursor, Claude Code, and OpenCode" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## FAQ

<details>
<summary><b>Can I run local LLMs smoothly without a discrete NVIDIA GPU (e.g. Intel Core Ultra / Arc laptops)?</b></summary>

Yes. OpenLoka is built specifically for everyday hybrid laptops — detecting Intel Arc WDDM shared GPU memory and P-Cores automatically while enabling UMA Full-GPU Direct and long-context KV quantization. A 32 GB Intel Arc 140T laptop runs 8B–14B models effortlessly, runs `Gemma-4-26B-A4B` directly on iGPU at `281 tok/s` prefill and `14.18 tok/s` decode, and streams 30B+ sparse MoE models smoothly.
</details>

<details>
<summary><b>Does Project Knowledge Base (RAG) evict my loaded GPU LLM or hallucinate numbers?</b></summary>

Zero GPU VRAM is touched. OpenLoka pins its `Apache-2.0` multilingual Embedding and Cross-Encoder Reranker models strictly to CPU P-Cores (`+0.0 MiB` GPU VRAM) so your active LLM stays 100% resident on the GPU. Pure-Rust parsers preserve PDF/Excel table headers, run offline OCR on scanned pages, and support **Strict Grounding** mode to abstain rather than invent unsupported figures.
</details>

<details>
<summary><b>How do I connect Cursor, Claude Code, or OpenCode to OpenLoka?</b></summary>

Open the **API Gateway** tab and copy the pre-filled configuration. OpenLoka serves both OpenAI-compatible endpoints (`http://127.0.0.1:11435/v1`) and Anthropic Messages (`http://127.0.0.1:11435`), with Auto-Wake on incoming requests and idle VRAM auto-unload. See the [API Integration Guide](guides/API-INTEGRATION.md).
</details>

<details>
<summary><b>Does OpenLoka upload my chats, files, or hardware specs?</b></summary>

Never. OpenLoka is **100% local-first with zero telemetry**. All conversations, documents, creative assets, and hardware fit calculations stay on your machine, and outbound model searches to HuggingFace / ModelScope contain zero hardware identifiers.
</details>

---

## User Guides

- **[Quickstart Guide](guides/QUICKSTART.md)** — First-run setup, zero-copy reuse of Ollama / LM Studio models, Pre-Flight preview, and organizing chats into Projects.
- **[API Integration Guide](guides/API-INTEGRATION.md)** — Connect **Cursor**, **Claude Code (CC Switch)**, **OpenCode**, and **Magpie** to `http://127.0.0.1:11435`.
- **[Intel Arc & MoE Tuning Guide](guides/INTEL-ARC-TUNING.md)** — Maximize throughput on Intel Core Ultra laptops (WDDM shared memory tuning, P-Core threading, and 30B+ MoE tips).

---

## Build from Source

**Prerequisites**: Node.js 22+, `pnpm` 10+, Rust stable toolchain (MSVC on Windows), and Visual Studio C++ Build Tools.

```bash
pnpm install

# Launch desktop app in dev mode
pnpm tauri dev

# Run full frontend & Rust verification
pnpm check:emoji
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# Build production Windows executable & installers (.exe / .msi)
pnpm tauri build
```

---

## Architecture

OpenLoka uses a strict unidirectional **3-Crate Cargo Workspace** paired with a **Feature-Sliced React 19** frontend (full release history in [CHANGELOG.md](CHANGELOG.md)):

```text
openloka/
├── crates/
│   ├── openloka-core/      # Pure domain logic (zero I/O): GGUF v2 parser, Auto-Tiering & UMA planner, 3-Tier RAG contracts, Security & ModelTrait classifiers, TS bindings (ts-rs)
│   └── openloka-runtime/   # Hardware probes (DXGI/PDH/P-Core), 3-lane ResourceGovernor, hot-pluggable engines, Local Studio 2.0, hybrid RAG & .loka-kb, Axum Gateway, SQLite WAL
├── src-tauri/              # Thin Tauri v2 desktop shell: IPC commands, System Tray, single-instance guard, Windows Job Object process lifecycle
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next (en-US / zh-TW / zh-CN)
```

---

## Contributing, Security & Commercial Editions

- **Contributing & Security**: Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request, and see [SECURITY.md](SECURITY.md) for private vulnerability reporting.
- **License & Trademarks**: OpenLoka Community Edition is developed by **[Tradex CO., LTD. (躍創科技股份有限公司)](https://www.tradex-tech.com/)** and dual-licensed under the **[GNU Affero General Public License v3.0 (`AGPL-3.0-only`)](LICENSE)** and **[Tradex Commercial Licenses](COMMERCIAL.md)**. See **[TRADEMARK.md](TRADEMARK.md)** for brand usage and anti-resale trademark rules.
- **Enterprise & OEM White-Label**: Need air-gapped group-policy governance, signed department `.loka-kb` knowledge mounts, compliance audit chains, or custom-branded AI PC OEM preloads? See **[COMMERCIAL.md](COMMERCIAL.md)** or contact [service@tradex-tech.com](mailto:service@tradex-tech.com).
