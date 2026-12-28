<p align="center">
  <img alt="OpenLoom × Tradex CO., LTD. — Local-First, Zero-Telemetry Desktop AI Studio for Everyday Laptops" src="assets/brand/readme-banner.png" width="100%">
</p>

<h1 align="center">OpenLoom</h1>

<p align="center">
  <b>OpenLoom × Tradex CO., LTD. (躍創科技股份有限公司)</b><br>
  <a href="README.md">繁體中文</a> | <a href="README.zh-CN.md">简体中文</a> | <strong>English</strong>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/License-Apache--2.0-blue.svg"></a>
  <a href="#quick-install"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg"></a>
  <a href="#architecture"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg"></a>
</p>

> **A local-first, zero-telemetry desktop AI runtime & creative studio built for everyday laptops — automatic hardware tiering, MoE hybrid offloading, hot-pluggable `llama.cpp` engines, offline Local Studio 2.0 image workflows, hardware-aware LMArena rankings, and a unified OpenAI + Anthropic local API gateway.**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoom Windows local LLM chat studio with Light/Dark themes, project folders, Rust syntax highlighting, and live TTFT telemetry" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoom is developed and open-sourced by **[Tradex CO., LTD. (躍創科技股份有限公司)](https://www.tradex-tech.com/)**. It runs **100% locally** with zero telemetry, zero hardware fingerprinting, and zero outbound hardware spec reporting.

---

## Screenshots

*All screenshots automatically follow your GitHub Light / Dark appearance.*

### Model Hub & Pre-Flight Fit (Repo-Grouped Aligned Table)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoom GGUF model search and Pre-Flight Fit preview across HuggingFace and ModelScope with hardware fit scores" src="assets/screenshots/models-light.png" width="100%">
</picture>

### Hardware & Engines (Symmetrical Live Telemetry & Quick Benchmark)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoom Intel Arc iGPU live VRAM monitoring, P-Core detection, and hot-pluggable llama.cpp engine manager" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### Local API Gateway (OpenAI + Anthropic Compatible)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoom local OpenAI and Anthropic compatible API gateway with one-click configs for Cursor, OpenCode, CC Switch, and Claude Code" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## Why OpenLoom?

Running local LLMs on everyday laptops usually hits three walls: **misdetected iGPU memory, duplicated model storage, and cryptic CLI flags.** OpenLoom removes all of them automatically:

| Common Pain Point | Typical Local Tools | OpenLoom |
| :--- | :--- | :--- |
| **iGPU / 30B MoE crashes with OOM or runs slowly** | Misread WDDM shared memory limits, crash, or drop to CPU | Detects **Intel Arc iGPU & P-Cores**, splits MoE layers across GPU + RAM, and auto-recovers on OOM |
| **Disk space wasted by duplicate copies** | Ollama, LM Studio, and other apps store separate copies | **Zero-copy read-only reuse** of local folders and existing Ollama / LM Studio models |
| **Downloading 15+ GB models blindly** | Find out it doesn't fit only after download finishes | **Pre-Flight Fit** inspects remote GGUF headers in ≤ 8 MiB to show exact memory fit before download |
| **Waiting for app updates to update `llama.cpp`** | Engine binary bundled inside the installer | **Hot-pluggable `llama.cpp`** with SHA-256 verification, version rollback, and offline `.zip` import |
| **Image generation/editing split across cloud & Python apps** | Juggling ComfyUI/Python setups or uploading private photos to the cloud | **Local Studio 2.0** runs 100% locally with zero Python, `sd-server` residency, cutout, erase, outpaint, upscale, and bidirectional GPU arbitration |
| **Painful setup for AI coding tools** | Single protocol only; VRAM stays locked when idle | **OpenAI + Anthropic** local gateway with Auto-Wake, idle VRAM unload, and 1-click config copy |

### Core Capabilities

| | |
| :--- | :--- |
| **Auto-Tiering & Speed Engine**<br>Hardware-class tuning (`CUDA` / `Vulkan` / `UMA` / `CPU`), **`NVMe Stretch` (`mmap` + `--cpu-moe` three-tier streaming for 80B–120B sparse MoE beyond physical RAM)**, Windows Commit & Hard Page Fault Swap Guards, 15s `llama-bench` auto-calibration, `ThinkingBudget` (`Auto / Off / Concise / Deep`), 8 GiB NVMe KV cache pool, SWA `--swa-full` cache reuse, `--slot-save-path` disk prefix cache, and auto-paired speculative decoding. | **Federated Model Hub, Security Shield & LMArena Rankings**<br>Built-in live **LMArena rankings** across LLM, Image/Edit, and Video with transparent **Pre-Flight** fit reasons, **Model Trust & Security Shield** (5-layer zero-telemetry defense: source trust tiers, `chat_template` scanning, ONNX path-traversal guards, streaming official Git LFS SHA-256 verification), and free `4 MiB` resumable chunked downloads. |
| **Local Studio 2.0 (Zero-Python Offline Studio)**<br>T2I & instruction editing (`Qwen-Image-2.1`, `FLUX.2 [klein]`, `Z-Image-Turbo`), **4-Step Lightning LoRA 1-Click Accelerator Packs (up to `6.72x` faster, 6 SHA-256-pinned official packs)**, **AI Video Workbench (`Wan 2.2 / Wan 2.1` T2V/I2V, RIFE ONNX `2x/3x` frame interpolation & native Windows H.264 `.mp4` export)**, hot-resident `sd-server`, offline ID Photo Studio (P0), offline OCR (`PP-OCRv4`, P1), Face Restore (`GFPGAN v1.4`, P2), AI Seamless Text Replace (P3), `RMBG-1.4`, `LaMa`, `Real-ESRGAN`, and bidirectional GPU release. | **Dual-Brain Multimodal & MCP Chat Studio**<br>Frameless unified titlebar, zero-occlusion reading layout, **Projects / Groups** sidebar, **Fast | Auto | Deep** routing pill, **VLM vision chat (auto-paired `mmproj`, paste-time prewarm, `image_url`-first)**, **sandboxed stdio MCP client (parallel execution, explicit per-call approval & risk escalation)**, and live TTFT / Decode / VRAM metrics. |
| **Harness-Grade Local API Gateway**<br>Runs on `http://127.0.0.1:11435` with full Tool Calling & Thinking SSE translation for **Cursor, OpenCode, CC Switch, Claude Code, and Magpie**. | **Hot-Pluggable Engines & 100% Zero Telemetry**<br>Decoupled `llama.cpp`, `sd.cpp`, ONNX Runtime, and Real-ESRGAN (with rollback & 3s benchmark), local SQLite WAL storage, zero fingerprinting, and Windows Job Object cleanup. |

---

## FAQ

<details>
<summary><b>Can I run local LLMs smoothly without a discrete NVIDIA GPU (e.g. Intel Core Ultra / Arc laptops)?</b></summary>

Yes. OpenLoom is built specifically for everyday hybrid laptops — detecting Intel Arc WDDM shared GPU memory and P-Cores automatically while defaulting to Vulkan and `q8_0` KV cache quantization. A 32GB Intel Arc laptop runs 8B–14B models comfortably and handles large MoE models like `Qwen3-Coder-30B-A3B` via hybrid GPU + RAM offloading.
</details>

<details>
<summary><b>If I already use Ollama or LM Studio, do I need to re-download my models?</b></summary>

No. Click **Scan Local + Ollama / LM Studio** inside the **Models** tab to mount and launch your existing GGUF files in **read-only, zero-copy** mode without duplicating disk usage.
</details>

<details>
<summary><b>How do I connect Cursor, Claude Code (CC Switch), or OpenCode to OpenLoom?</b></summary>

Open the **API Gateway** tab and copy the pre-filled snippet. OpenLoom serves both OpenAI-compatible endpoints (`http://127.0.0.1:11435/v1`) and Anthropic Messages (`http://127.0.0.1:11435`), with Auto-Wake on incoming requests and idle VRAM auto-unload. See the [API Integration Guide](guides/API-INTEGRATION.md).
</details>

<details>
<summary><b>Does OpenLoom upload my chats or hardware specs?</b></summary>

Never. OpenLoom is **100% local-first with zero telemetry**. All conversations, project groups, and fit scoring run locally, and outbound searches to HuggingFace / ModelScope contain zero hardware data.
</details>

---

## Quick Install

### Windows 10/11 (x64)

Download the latest installer from **[GitHub Releases](https://github.com/tradex-tech/openloom/releases)**:

- `OpenLoom_0.4.2_x64-setup.exe` (NSIS installer, recommended)
- `OpenLoom_0.4.2_x64_en-US.msi` (MSI enterprise installer)

### First Run (3 Steps)

1. Open **Hardware & Engines** → click **Fetch Official Releases** to install `llama.cpp` (or import an offline `.zip`).
2. Open **Models** → scan your local folders / Ollama / LM Studio, or search & preview GGUF models with **Pre-Flight Fit**.
3. Click the **top-right status pill** from any page → select a model and click **Start Model**.

---

## User Guides

- **[Quickstart Guide](guides/QUICKSTART.md)** — Engine setup, reusing Ollama / LM Studio libraries, Pre-Flight preview, and organizing chats into Projects.
- **[API Integration Guide](guides/API-INTEGRATION.md)** — Connect **Cursor**, **OpenCode**, **CC Switch / Claude Code**, and **Magpie** to `http://127.0.0.1:11435` with Auto-Wake & System Tray residency.
- **[Intel Arc & MoE Tuning Guide](guides/INTEL-ARC-TUNING.md)** — Get maximum speed on Intel Core Ultra laptops (WDDM shared memory override, P-Core threading, and running 30B MoE models smoothly on 32GB RAM).

---

## Build from Source

### Prerequisites

- Node.js 22+ & `pnpm` 10+
- Rust stable toolchain (MSVC on Windows)
- Visual Studio Build Tools (C++ desktop workload)

### Commands

```bash
# Install frontend dependencies
pnpm install

# Launch desktop app in dev mode
pnpm tauri dev

# Verify frontend & Rust workspace
pnpm check:emoji
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# Build Windows Release executable & installers (.exe / .msi)
pnpm tauri build
```

---

## Architecture

OpenLoom follows a strict unidirectional **3-Crate Cargo Workspace** paired with a **Feature-Sliced React 19** frontend:

```text
openloom/
├── crates/
│   ├── openloom-core/      # Pure domain logic: GGUF parser, Auto-Tiering planner, Studio capability & edit strategy, LMArena ranking DTOs, fit scoring, TS bindings (ts-rs)
│   └── openloom-runtime/   # Hardware probing (DXGI/PDH/P-Core), EngineRegistry, 4 MiB chunked downloader & Pre-Flight, Local Studio (catalog/, service/, sd-server, ONNX, Real-ESRGAN), Axum Gateway, SQLite WAL
├── src-tauri/              # Thin Tauri v2 shell: IPC commands, System Tray, single-instance guard, Job Object lifecycle
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next (modular core/ipc/ & features/studio/, zh-TW / zh-CN / en-US)
```

---

## Roadmap

| Version | Highlights |
| :--- | :--- |
| **v0.1.0 – v0.1.1** *(Released)* | Windows x64 Auto-Tiering, hot-pluggable `llama.cpp`, MoE hybrid offloading & OOM recovery, zero-copy Model Hub + Pre-Flight Fit, Dual-Theme Bento UI with Chat Projects/Groups, OpenAI + Anthropic local gateway |
| **v0.2.0 – v0.2.4** *(Released)* | **Local Studio 2.0 + Offline ID Photo Studio (P0)** (`sd-server` residency, `/v1/images/edits`, 4-step Lightning LoRA, pooled `RMBG-1.4`, `LaMa`, `Real-ESRGAN`, Outpaint & Masked Inpaint, GPU arbiter), **Universal Speed Engine (S1–S3)** (15s `llama-bench` calibration, `--swa-full`, `--slot-save-path`, Windows Commit Guard, auto-paired speculative decoding, Dual-Brain `openloom/auto`/`fast`/`deep`), **`NVMe Stretch` (80B–120B sparse MoE)**, live LMArena rankings, and `4 MiB` chunked downloader |
| **v0.2.5 – v0.3.0** *(Released)* | **Pro Studio Toolbox P1–P3** (offline `PP-OCRv4` OCR, `YuNet + GFPGAN v1.4` Face Restore, AI Seamless Text Replace & Retouch Presets), **AI Video Workbench** (`Wan 2.2 / Wan 2.1` T2V/I2V, LMArena Video rankings & frame extraction), **VLM (`mmproj`) multimodal chat**, and **sandboxed stdio MCP client** |
| **v0.4.0 – v0.4.2** *(Released)* | **Foundation vNext** (CLI capability probing, VLM paste-time prewarm, `ResourceGovernor`, `ThinkingBudget`, 8 GiB NVMe KV cache pool, Hard Page Fault Swap Guard, RIFE ONNX `2x/3x` interpolation, native Windows Media Foundation H.264 `.mp4` muxer), **Model Trust & Security Shield** (secure-by-default 5-layer defense), and **4-Step Lightning LoRA 1-Click Accelerator Packs** (6 SHA-256-pinned packs, up to `6.72x` faster on `sd-server`) |
| **v0.4.x** *(Upcoming)* | Serial multi-model comparison benchmark arena, zero-PII anonymous hardware scorecard, and real-hardware `Wan 2.2` dual-expert 4-step LoRA video verification |
| **v0.5.0** *(Planned)* | Offline project knowledge base (`sqlite-vec` PDF / Word / Markdown RAG), plus formal macOS (Metal / MLX / oMLX) and Linux builds |

---

## Contributing & Security

- Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.
- To report security vulnerabilities privately, see [SECURITY.md](SECURITY.md).

---

## Commercial & Enterprise Support

OpenLoom is maintained by **Tradex CO., LTD. (躍創科技股份有限公司)**. For enterprise editions, private deployment, team governance, custom integrations, or commercial licensing inquiries:

- **Website**: https://www.tradex-tech.com/
- **Email**: [service@tradex-tech.com](mailto:service@tradex-tech.com)
- **Phone**: +886-2-7742-0441 (`02-7742-0441`)

---

## License & Trademarks

- Source code is licensed under the **[Apache License 2.0](LICENSE)**. See [NOTICE](NOTICE) for copyright attribution.
- The **OpenLoom** and **Tradex** names, logos, and brand marks are trademarks of **Tradex CO., LTD. (躍創科技股份有限公司)** and are not granted under the Apache-2.0 license.
