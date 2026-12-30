<p align="center">
  <img alt="OpenLoka × Tradex CO., LTD. — Local-First, Zero-Telemetry Desktop AI Studio for Everyday Laptops" src="assets/brand/readme-banner.png" width="100%">
</p>

<h1 align="center">OpenLoka</h1>

<p align="center">
  <b>OpenLoka × Tradex CO., LTD. (躍創科技股份有限公司)</b><br>
  <a href="README.md">繁體中文</a> | <a href="README.zh-CN.md">简体中文</a> | <strong>English</strong>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/License-Apache--2.0-blue.svg"></a>
  <a href="#quick-install"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg"></a>
  <a href="#architecture"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg"></a>
</p>

> **A local-first, zero-telemetry desktop AI runtime & creative studio built for everyday laptops — automatic hardware tiering with UMA Full-GPU Direct acceleration, zero-VRAM-contention commercial 3-tier offline Project Knowledge Base RAG, hot-pluggable `llama.cpp` engines, zero-Python offline Local Studio 2.0 image & video workflows, hardware-aware LMArena rankings, and a unified OpenAI + Anthropic local API gateway.**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoka Windows local LLM chat studio with Light/Dark themes, project folders, Rust syntax highlighting, and live TTFT telemetry" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoka is developed and open-sourced by **[Tradex CO., LTD. (躍創科技股份有限公司)](https://www.tradex-tech.com/)**. It runs **100% locally** with zero telemetry, zero hardware fingerprinting, and zero outbound hardware spec reporting.

---

## Screenshots

*All screenshots automatically follow your GitHub Light / Dark appearance.*

### Model Hub & Pre-Flight Fit (Repo-Grouped Aligned Table)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoka GGUF model search and Pre-Flight Fit preview across HuggingFace and ModelScope with hardware fit scores" src="assets/screenshots/models-light.png" width="100%">
</picture>

### Hardware & Engines (Symmetrical Live Telemetry & Quick Benchmark)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoka Intel Arc iGPU live VRAM monitoring, P-Core detection, and hot-pluggable llama.cpp engine manager" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### Local API Gateway (OpenAI + Anthropic Compatible)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoka local OpenAI and Anthropic compatible API gateway with one-click configs for Cursor, OpenCode, CC Switch, and Claude Code" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## Why OpenLoka?

Running local LLMs on everyday laptops usually hits three walls: **misdetected iGPU memory, duplicated model storage, and cryptic CLI flags.** OpenLoka removes all of them automatically:

| Common Pain Point | Typical Local Tools | OpenLoka |
| :--- | :--- | :--- |
| **iGPU / 26B–30B MoE crashes with OOM or runs slowly** | Misread WDDM shared memory limits, double-`mmap` thrash, or drop to slow `--cpu-moe` | Detects **Intel Arc iGPU & P-Cores**, unlocks **UMA Full-GPU Direct (`--load-mode none --moe-cache-fit`, `5.9x` faster prefill & `+63%` faster decode)**, and streams oversized MoE across 3 tiers |
| **Local RAG evicts your LLM from VRAM & mangles tables** | Embedding/Reranker steals GPU VRAM; shattered spreadsheet headers cause hallucinated numbers | **CPU P-Core zero-VRAM two-stage hybrid retrieval + Cross-Encoder rerank (`< 150 ms`)**, header-preserving Excel/PDF chunks, automatic offline OCR on scanned PDFs, and Strict Grounding abstention |
| **Disk space wasted by duplicate copies** | Ollama, LM Studio, and other apps store separate copies | **Zero-copy read-only reuse** of local folders and existing Ollama / LM Studio models |
| **Downloading 15+ GB models blindly** | Find out it doesn't fit only after download finishes | **Pre-Flight Fit** inspects remote GGUF headers in ≤ 8 MiB to show exact memory fit before download |
| **Waiting for app updates to update `llama.cpp`** | Engine binary bundled inside the installer | **Hot-pluggable `llama.cpp`** with SHA-256 verification, version rollback, and offline `.zip` import |
| **Image generation/editing split across cloud & Python apps** | Juggling ComfyUI/Python setups or uploading private photos to the cloud | **Local Studio 2.0** runs 100% locally with zero Python, `sd-server` residency, cutout, erase, outpaint, upscale, and bidirectional GPU arbitration |
| **Painful setup for AI coding tools** | Single protocol only; VRAM stays locked when idle | **OpenAI + Anthropic** local gateway with Auto-Wake, idle VRAM unload, and 1-click config copy |

### Core Capabilities

| | |
| :--- | :--- |
| **Auto-Tiering & Speed Engine**<br>Hardware-class tuning (`CUDA` / `Vulkan` / `UMA` / `CPU`), **UMA Full-GPU Direct (`--load-mode none --moe-cache-fit`, measured `5.9x` faster prefill at `281.5 t/s` & `+63%` faster decode at `14.18 t/s` on `Gemma-4-26B`)**, **`NVMe Stretch` (80B–120B sparse MoE 3-tier streaming)**, long-context asymmetric **`-ctk q8_0 -ctv iq4_nl`** KV cache, **4 SHA-256-pinned LLM Speculative Drafter Packs (guarded by a 5s Empirical Speedup Gate `>= 1.15x`)**, Windows Commit Guard, 15s `llama-bench` calibration, `ThinkingBudget`, and 8 GiB NVMe KV slot pool. | **Commercial 3-Tier Zero-VRAM Offline Project Knowledge Base (RAG)**<br>100% `Apache-2.0` dual ONNX engine (`IBM Granite-97M-Multilingual-R2` + `mMARCO-mMiniLMv2-L12` INT8) pinned to **CPU P-Cores (`+0.0 MiB` GPU VRAM contention — resident 26B LLM stays 100% hot)**; pure-Rust parsing for **PDF tables & scanned PDFs (auto-relayed to offline `PP-OCRv4`), header-preserving Excel `.xlsx/.csv`, Word `.docx`, Markdown & code**; adaptive **Tier 1 Full-Context KV / Tier 2 `FTS5+f16` RRF + Cross-Encoder Rerank (`< 150 ms`) / Tier 3 4-step Agentic KB verification tools**, Strict Grounding anti-hallucination abstention, and clickable parent-block table-highlighting citation previews. |
| **Local Studio 2.0 (Zero-Python Image & Video Studio)**<br>T2I & instruction editing (`Qwen-Image-2.1`, `FLUX.2 [klein]`, `Z-Image-Turbo`), **4-Step Lightning LoRA 1-Click Accelerator Packs (up to `6.72x` faster, 6 SHA-256-pinned official packs)**, **`TaylorSeer` high-PSNR DiT feature caching (`30.85 dB`, `1.44x` faster)**, **non-destructive sub-second `sd-server` cancel (`/sdcpp/v1/jobs/<id>/cancel`, `< 1s` hot resume without reloading weights)**, **AI Video Workbench (`Wan 2.2 A14B` UMA disk streaming, RIFE ONNX `2x/3x` & native H.264 `.mp4`)**, offline ID Photo Studio (P0), offline OCR (P1), Face Restore (P2), AI Seamless Text Replace (P3), `RMBG-1.4`, `LaMa`, `Real-ESRGAN`, and 3-lane `ResourceGovernor` arbitration. | **Federated Model Hub, Security Shield, Arena & MCP Studio**<br>Built-in live **LMArena rankings** across LLM, Image/Edit, and Video with **Pre-Flight** fit reasons, **Model Trust & Security Shield** (5-layer zero-telemetry defense: source trust tiers, `chat_template` scanning, ONNX path-traversal guards, streaming SHA-256 verification, and untrusted RAG documents enforcing explicit human MCP approval), **Serial Multi-Model Benchmark Arena & Zero-PII Anonymous Hardware Scorecard**, **Fast | Auto | Deep** routing, **VLM paste-time prewarm**, and `4 MiB` resumable chunked downloads. |
| **Harness-Grade Local API Gateway**<br>Runs on `http://127.0.0.1:11435` serving both OpenAI and Anthropic Messages (full Tool Calling, Thinking SSE translation, and zero-VRAM-contention `openloka/embed` `POST /v1/embeddings`) for **Cursor, OpenCode, CC Switch, Claude Code, and Magpie**. | **Hot-Pluggable Engines & 100% Zero Telemetry**<br>Decoupled `llama.cpp`, `sd.cpp`, ONNX Runtime, and Real-ESRGAN (with rollback & 3s benchmark), local SQLite WAL storage, zero fingerprinting, and Windows Job Object cleanup. |

---

## FAQ

<details>
<summary><b>Can I run local LLMs smoothly without a discrete NVIDIA GPU (e.g. Intel Core Ultra / Arc laptops)?</b></summary>

Yes. OpenLoka is built specifically for everyday hybrid laptops — detecting Intel Arc WDDM shared GPU memory and P-Cores automatically while enabling **UMA Full-GPU Direct (`--load-mode none --moe-cache-fit`)** and asymmetric `q8_0 / iq4_nl` long-context KV quantization. A 32GB Intel Arc 140T laptop runs 8B–14B models effortlessly and runs `Gemma-4-26B-A4B` directly on iGPU at **`281 tok/s` prefill and `14.18 tok/s` decode**, as well as 30B+ sparse MoE models.
</details>

<details>
<summary><b>What document formats does Project Knowledge Base (RAG) support, and does it evict my loaded GPU LLM?</b></summary>

Zero GPU VRAM is touched. OpenLoka pins its `Apache-2.0` multilingual Embedding and Cross-Encoder Reranker models strictly to **CPU P-Cores (`+0.0 MiB` GPU VRAM)** so your active LLM stays 100% resident on the GPU. Pure-Rust parsers ingest **PDFs (including multi-column tables and scanned PDFs via built-in offline `PP-OCRv4`), header-preserving Excel spreadsheets (`.xlsx/.xls/.ods/.csv`), Word (`.docx`), Markdown, and source code** — with an optional **Strict Grounding** mode that explicitly abstains rather than hallucinating unsupported figures.
</details>

<details>
<summary><b>If I already use Ollama or LM Studio, do I need to re-download my models?</b></summary>

No. Click **Scan Local + Ollama / LM Studio** inside the **Models** tab to mount and launch your existing GGUF files in **read-only, zero-copy** mode without duplicating disk usage.
</details>

<details>
<summary><b>How do I connect Cursor, Claude Code (CC Switch), or OpenCode to OpenLoka?</b></summary>

Open the **API Gateway** tab and copy the pre-filled snippet. OpenLoka serves both OpenAI-compatible endpoints (`http://127.0.0.1:11435/v1`) and Anthropic Messages (`http://127.0.0.1:11435`), with Auto-Wake on incoming requests and idle VRAM auto-unload. See the [API Integration Guide](guides/API-INTEGRATION.md).
</details>

<details>
<summary><b>Does OpenLoka upload my chats or hardware specs?</b></summary>

Never. OpenLoka is **100% local-first with zero telemetry**. All conversations, project groups, and fit scoring run locally, and outbound searches to HuggingFace / ModelScope contain zero hardware data.
</details>

---

## Quick Install

### Windows 10/11 (x64)

Download the latest installer from **[GitHub Releases](https://github.com/tradex-tech/openloka/releases)**:

- `OpenLoka_0.5.1_x64-setup.exe` (NSIS installer, recommended)
- `OpenLoka_0.5.1_x64_en-US.msi` (MSI enterprise installer)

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

OpenLoka follows a strict unidirectional **3-Crate Cargo Workspace** paired with a **Feature-Sliced React 19** frontend:

```text
openloka/
├── crates/
│   ├── openloka-core/      # Pure domain logic: GGUF parser, Auto-Tiering & UMA Direct planner, 3-Tier Project RAG (rag/), enterprise governance contracts (commercial/), accelerator & scorecard DTOs, TS bindings (ts-rs)
│   └── openloka-runtime/   # Hardware probing (DXGI/PDH/P-Core), 3-lane ResourceGovernor, 2-layer zero-copy AppPaths, pluggable extension seams (extensions/), multi-source hybrid reranker & .loka-kb packager (rag/), Local Studio, Axum Gateway, SQLite WAL
├── src-tauri/              # Thin Tauri v2 shell (run_with_context_and_extensions): IPC commands, System Tray, single-instance guard, Job Object lifecycle
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next (modular core/ipc/, features/chat/rag/ & features/studio/, zh-TW / zh-CN / en-US)
```

---

## Roadmap

| Version | Highlights |
| :--- | :--- |
| **v0.1.0 – v0.1.1** *(Released)* | Windows x64 Auto-Tiering, hot-pluggable `llama.cpp`, MoE hybrid offloading & OOM recovery, zero-copy Model Hub + Pre-Flight Fit, Dual-Theme Bento UI with Chat Projects/Groups, OpenAI + Anthropic local gateway |
| **v0.2.0 – v0.2.4** *(Released)* | **Local Studio 2.0 + Offline ID Photo Studio (P0)** (`sd-server` residency, `/v1/images/edits`, 4-step Lightning LoRA, pooled `RMBG-1.4`, `LaMa`, `Real-ESRGAN`, Outpaint & Masked Inpaint, GPU arbiter), **Universal Speed Engine (S1–S3)** (15s `llama-bench` calibration, `--swa-full`, `--slot-save-path`, Windows Commit Guard, auto-paired speculative decoding, Dual-Brain `openloka/auto`/`fast`/`deep`), **`NVMe Stretch` (80B–120B sparse MoE)**, live LMArena rankings, and `4 MiB` chunked downloader |
| **v0.2.5 – v0.3.0** *(Released)* | **Pro Studio Toolbox P1–P3** (offline `PP-OCRv4` OCR, `YuNet + GFPGAN v1.4` Face Restore, AI Seamless Text Replace & Retouch Presets), **AI Video Workbench** (`Wan 2.2 / Wan 2.1` T2V/I2V, LMArena Video rankings & frame extraction), **VLM (`mmproj`) multimodal chat**, and **sandboxed stdio MCP client** |
| **v0.4.0 – v0.4.3** *(Released)* | **Foundation vNext**, **Model Trust & Security Shield** (secure-by-default 5-layer defense), **4-Step Lightning LoRA 1-Click Accelerator Packs** (up to `6.72x` faster), **Serial Multi-Model Benchmark Arena & Zero-PII Anonymous Hardware Scorecard** (960px SVG / 2x PNG / Markdown / JSON), and **real-hardware verified `Wan 2.2 A14B` UMA disk streaming + dual-expert 4-step LoRA + RIFE ONNX `.mp4`** |
| **v0.5.0** *(Released)* | **Commercial 3-Tier Zero-VRAM Offline Project Knowledge Base RAG** (100% `Apache-2.0` `Granite-97M-R2 + mMARCO-mMiniLMv2` `CpuPcore` `< 150 ms` hybrid rerank, PDF tables + scanned PDF offline OCR, Excel `calamine` header preservation, Word `.docx`, 4-step Agentic KB verification tools, Strict Grounding abstention, clickable parent-block previews, Gateway `POST /v1/embeddings`), **UMA Full-GPU Direct Breakthrough** (`--load-mode none --moe-cache-fit`, `5.9x` prefill & `+63%` decode on `Gemma-4-26B`), **`sd.cpp` `TaylorSeer` (`30.85 dB`) + sub-second hot cancel**, **4 SHA-256 LLM Speculative Drafter Packs + 5s Empirical Speedup Gate**, and unified 3-lane `ResourceGovernor` architecture |
| **v0.5.1** *(Released)* | **Precision Desktop Instrument Upgrade**: Topbar 48px **3-Lane Compute Readout & Popover** (live `GPU / P-Core / NVMe` telemetry, `rag_query`/`rag_ingest` latency in `ms`, KV prefix pool stats & inline release), left-aligned **Hardware-Aware Chat Workbench Sheet** (1-click model launch, 0-model 3-step checklist, compact running strip, zero AI-slop empty states), and responsive `1200px` titlebar spacing |
| **v0.6.0** *(Architecture Ready)* | **Open-Core Pluggable Governance & Multi-Source `.loka-kb` Foundation**: 2-layer zero-copy `AppPaths`, low-level `OutboundNetworkGate` air-gapped enforcement, backend `PolicyEngine` (MCP process gating & Gateway CSRF hardening), multi-source 3-tier RAG & portable `.loka-kb` packs; followed by macOS (Apple Silicon Metal / MLX) and Linux installer builds |

---

## Contributing & Security

- Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.
- To report security vulnerabilities privately, see [SECURITY.md](SECURITY.md).

---

## Editions: Community / Enterprise / OEM White-Label

OpenLoka follows an **Open-Core** model developed and maintained by **Tradex CO., LTD. (躍創科技股份有限公司)**:

| Capability & Licensing | **Community Edition** *(This Repo)* | **Enterprise Edition** *(Commercial)* | **OEM / AI PC White-Label** *(Commercial)* |
| :--- | :--- | :--- | :--- |
| **Local LLM Runtime, Local Studio 2.0, Personal 3-Tier RAG & Local API Gateway** | Included (100% free, zero telemetry) | Included | Included (modular tab customization) |
| **Offline Ed25519 Licensing & Air-Gapped Zero-Packet Policy Lockdown** | — | Offline Ed25519 license + Windows `HKLM` GPO / Intune MDM signed policy enforcement | Factory offline policy presets supported |
| **Department Shared Read-Only `.loka-kb` Mounts & NAS/SMB Local SSD Caching** | Personal `.loka-kb` export included | Signed NAS/SMB auto-mounts, local SSD staging & cross-source hybrid reranking | Preloaded product / vertical `.loka-kb` packs |
| **Tamper-Evident SHA-256 Hash-Chained Compliance Audit Logs & `.zip` Export** | — | `MetadataOnly` (zero plaintext) / `FullContent` rotating hash chain & verifier CLI | Optional |
| **Multi-User `ProgramData` Zero-Copy Seed Preloading & Full White-Label Rights** | Derivative redistributions must retain [NOTICE](NOTICE) attribution and may not use OpenLoka trademarks | Internal enterprise branding options | Custom brand identity, icons, Bundle ID, ports & commercial waiver of `NOTICE` UI attribution |
| **License** | **[Apache License 2.0](LICENSE)** | **Tradex Commercial Enterprise License** | **Tradex Commercial OEM License** |

For **OpenLoka Enterprise** POCs and subscriptions, or **OpenLoka OEM** hardware / system-integrator white-label partnerships, contact us directly:

- **Website**: https://www.tradex-tech.com/
- **Email**: [service@tradex-tech.com](mailto:service@tradex-tech.com)
- **Phone**: +886-2-7742-0441 (`02-7742-0441`)

---

## License & Trademarks

- **Community Open-Source License**: The **OpenLoka Community Edition** source code in this public repository is licensed under the **[Apache License 2.0](LICENSE)**. See **[NOTICE](NOTICE)** for copyright and mandatory Section 4(d) attribution requirements on derivative distributions.
- **Commercial Proprietary Editions**: **OpenLoka Enterprise Edition** and **OpenLoka OEM / White-Label Edition** modules, offline signing toolchains, and white-label redistribution rights without Apache-2.0 Section 4(d) `NOTICE` UI attribution are proprietary commercial offerings of **Tradex CO., LTD.** and are not granted under Apache-2.0.
- **Trademarks**: The **OpenLoka**, **Tradex**, and **躍創科技** names, logos, icons, and brand marks are trademarks of **Tradex CO., LTD. (躍創科技股份有限公司)** and may not be used to endorse, promote, or distribute modified or commercial products without prior written permission.
