# Changelog

All notable changes to **OpenLoka** (formerly *OpenLoom* prior to `v0.5.0`) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.1] - 2026-12-29

**Precision Desktop Instrument Upgrade: Topbar 3-Lane Compute Readout & Popover, Left-Aligned Hardware-Aware Chat Workbench Sheet**.

### Added
- **Topbar 3-Lane Compute Readout & Popover (`ComputeLanesControl`)**:
  - Replaced the single topbar status pill with a recessed precision readout showing live primary GPU, P-Core auxiliary, and NVMe tiered compute lanes (`Idle · Arc 140T | GPU · P · NVMe`) — monochrome when idle, semantic signal colors only when active.
  - Clicking opens a crisp `352px` diagnostic popover backed by `ComputeLanesSnapshot` (`get_compute_lanes_snapshot`), real-time `ResourceGovernor::acquire_aux_cpu_named` telemetry (`runtime://lanes-changed` with last P-Core task latency in `ms` for `rag_query` / `rag_ingest`), `KvCachePool::stats()`, live RAM segmented bar, and inline GPU **Release** controls.
- **Left-Aligned Hardware-Aware Chat Workbench Sheet (`ChatWorkbenchSheet`)**:
  - Replaced the centered `<Sparkles />` empty state and `OnboardingBanner` with a calm, hairline-divided workbench sheet featuring a real hardware spec strip (`GPU · RAM · P-Core · Direct Budget`) and automatic 3-state routing:
    - **Ready Models (Idle)**: 1-click原地 model launch (`[Load]`), parameter tuning shortcut, Project Knowledge Base entry, and zero-copy external model scan.
    - **First-Run Checklist (0 Models)**: 3-step engine check, zero-copy Ollama/LM Studio scan, and budget-matched model spec guidance.
    - **Active Session Strip (Running)**: Compact single-row status strip (`model · placement · backend · CTX · KB docs`) keeping the chat canvas uncluttered.
- **Trilingual Precision Copy (`zh-TW` / `zh-CN` / `en-US`)**: Added calm, factual `lanes.*` and `workbench.*` localization keys with zero emojis and zero hype language.

### Fixed
- **1200px Default Titlebar Breathing Room**: Tightened center nav padding and readout width and set the topbar version badge to `xl:inline-flex` so brand, navigation pills, and the 3-lane readout never overlap at the default `1200px` window width.
- **Popover Opacity & Metadata Deduplication**: Removed fade-in animation from the compute lanes popover so it renders instantaneously opaque with zero bleed-through, and deduplicated the `MoE` tag next to model architecture metadata.

## [0.5.0] - 2026-12-29

**Official Rebrand to OpenLoka (`openloka`), Commercial 3-Tier Zero-VRAM-Contention Offline Project Knowledge Base (RAG), UMA Full-GPU Direct Breakthrough (`5.9x` Prefill / `+63%` Decode), `sd.cpp` TaylorSeer + Sub-Second Hot Cancel, 1-Click LLM Speculative Drafter Packs & Unified 3-Lane ResourceGovernor**.

### Added
- **Official Product Rebrand (`OpenLoom` -> `OpenLoka`) with Zero-Data-Loss Migration**:
  - Renamed product, Tauri bundle identifier (`com.tradex-tech.openloka`), desktop binary (`openloka`), and Cargo workspace crates (`openloka-core`, `openloka-runtime`).
  - Added automatic `O(1)` startup directory & SQLite path migration (`%LOCALAPPDATA%\OpenLoom` -> `%LOCALAPPDATA%\OpenLoka`, `openloom.db` -> `openloka.db`) rewriting stored engine, model, studio asset, and KV cache paths seamlessly without re-downloading any files, while preserving backwards compatibility for `openloom/*` gateway virtual model aliases and historical Arena scorecards.
- **Commercial 3-Tier Zero-VRAM Offline Project Knowledge Base RAG (`Apache-2.0 / MIT`)**:
  - **Empirical Dual-Engine Lock (`CpuPcore`, `+0.0 MiB` GPU VRAM)**: Locked 100% `Apache-2.0` SHA-256-pinned `IBM Granite-Embedding-97M-Multilingual-R2 (INT8)` (`384`-dim) + `mMARCO-mMiniLMv2-L12-H384 (INT8)` (`~247 MiB` total) pinned to physical CPU P-Cores so resident 26B+ GPU LLMs experience zero eviction; includes `warm_rag_engine_cpu_pcore()` one-shot INT8 PrePack warmup cutting first-query latency from `3.23s` to **`131–144 ms`** across prose, 60-row spreadsheets, and code.
  - **Pure-Rust Enterprise Parsers (`MIT / Apache-2.0`, zero `AGPL`)**: Native parsing for PDF (multi-column table reconstruction + automatic scanned/textless PDF page rasterization relayed to offline `PP-OCRv4 ONNX`), Excel/ODS/CSV (`calamine` with frozen header rows preserved on every parent/child chunk), Word (`.docx`), Markdown, and source code with exact `Lstart-Lend` line ranges.
  - **3-Tier Adaptive Router, Strict Grounding & Security Integration**: SQLite migration `0010_project_rag.sql` (`FTS5` + `f16` vector BLOBs); Tier 1 lossless Full-Context KV (`<= 6,000 tok`), Tier 2 `FTS5 BM25 + SIMD f16 RRF -> Cross-Encoder Reranker` (`<= 180 ms` kill gate), and Tier 3 zero-process-overhead Agentic KB verification tools (`kb_search`, `kb_list_documents`, `kb_read_section`, `kb_query_table`, capped at 4 steps); Strict Grounding anti-hallucination abstention (`rerank_prob < 0.35`); KV-prefix-safe `<project_knowledge untrusted="true">` last-turn injection escalating external MCP tool calls to mandatory human approval; and asymmetric `-ctk q8_0 -ctv iq4_nl` KV quantization on `>= 24K` contexts.
  - **Chat Knowledge Drawer, Citation Chips & Gateway Embeddings**: Slide-over **Project Knowledge Base** Bento drawer, inline clickable `[S1]` badges, `CitationChipsBar`, table-row-highlighting `CitationPreviewModal`, 9 `rag_*` Tauri IPC commands, and zero-VRAM `openloom/embed` on `GET /v1/models` & `POST /v1/embeddings` (`float` & `base64`).
- **UMA Full-GPU Direct Breakthrough (`5.9x` Prefill & `+63%` Decode)**:
  - Upgraded `openloom-core` Auto-Tiering Planner on `UnifiedMemoryIgpu` (e.g. 32 GB Intel Core Ultra / Arc 140T) to replace conservative `--cpu-moe` and double-`mmap` page thrashing (`69.6s` load) with **`-ngl 99 --moe-cache-fit` / `--load-mode none`** (`19.6s` load, **`267–281 tok/s` prefill = `5.6x–5.9x` faster**, **`14.18 tok/s` decode = `+63%` faster** on `Gemma-4-26B-A4B`).
- **1-Click LLM Speculative Drafter Packs & 5-Second Empirical Speedup Gate**:
  - Added 4 SHA-256-pinned official Dense (14B–70B) Drafter packs (`llm_accelerators.rs`), `4 MiB` resumable `SecurityGate` installer, 5-second Empirical Speedup Gate (`>= 1.15x` net speedup & `<= +350 ms` TTFT delta required to auto-enable; sparse MoE ngram/unverified speculation blocked), and cross-domain normalized `<UnifiedAcceleratorPacksCard />` across LLM, Image, and Video.
- **Studio `TaylorSeer` High-PSNR Caching & Sub-Second Non-Destructive Cancel**:
  - Replaced lossy `easycache` (`26.33 dB`) with per-request `StudioCacheMode::TaylorSeer` (`threshold=0.16,warmup=3`, **`30.85 dB` PSNR** at `1.40x–1.44x` sampling speedup) and wired `/sdcpp/v1/capabilities` + `/sdcpp/v1/jobs/<id>/cancel` so cancelling mid-render preserves `sd-server` VRAM weights (`< 1s` hot resume vs `52s` cold reload).

### Changed
- **Unified 3-Lane `ResourceGovernor` & Modular Decomposition**: Consolidated `fabric/{onnx_pool.rs, onnx_installer.rs, download_stream.rs}` (`CpuPcore` vs `PrimaryGpuDirectMl`), eliminated `ExternalGpuReleaseFn` callback coupling, and decomposed oversized backend and frontend modules (`sdcpp/`, `edit/`, `gateway/anthropic/`, `sd_server/`, `planner/`, `chat/`, `rankings/`, `prompt-bar/`) so all refactored and new modules remain strictly `<= 450` lines.

## [0.4.3] - 2026-12-28

**Serial Multi-Model Comparison Benchmark Arena, Zero-PII Anonymous Hardware Scorecard & Verified Wan 2.2 A14B UMA Video Pipeline**.

### Added
- **Serial Multi-Model Benchmark Arena (`d3706a5`)**:
  - Pure-core validation & deduplication (`1–6` models), 4 prompt presets (`Coding`, `Reasoning`, `Creative`, `Multilingual`), and rounded anonymous hardware specs (`crates/openloom-core/src/arena.rs`).
  - SQLite migration `0009_benchmark_arena.sql` & `store/arena.rs`, single-GPU-safe serial `ArenaService` (`arena://entry-update`, `arena://token`, `arena://run-done`, auto-continue on error, cancellation, and idle VRAM restore), and 7 Tauri IPC commands (`src-tauri/src/commands/arena.rs`).
  - New **Arena** topbar tab with collapsible history sidebar, metrics comparison table, 2-column side-by-side response cards with winner toggle and inline Markdown rendering, 3-locale i18n parity, `0` raw `<select>`, and `0` UI emojis.
- **Zero-PII Anonymous Hardware Scorecard**:
  - Exports strictly anonymized hardware specs (rounded GB capacities; zero hostnames, usernames, paths, prompts, outputs, or UUIDs) in 3 local formats via `ScorecardModal`: dark Bento **960px Visual SVG Card** (plus 2x client-side PNG download), **GitHub-Flavored Markdown**, and **JSON**.
- **Isolated Real-Hardware Video E2E Harness**:
  - Added ignored `video_wan22_e2e_verify` test verifying `Wan 2.2 A14B` + SHA-256-pinned dual-expert `lightx2v` 4-step LoRA + `RIFE ONNX 2x` + Windows Media Foundation H.264 `.mp4` end-to-end (`640x368`, 9 keyframes -> 17 frames @ 16fps in `225.4s` on Zenbook Intel Arc 140T; `ftyp/moov/avc1` valid, crisp thumbnail, frame-extraction lineage verified).

### Fixed
- **Wan 2.2 A14B UMA Out-of-Memory Root Cause (`f62dcb1`)**: Automatically enables `--mmap --params-backend diffusion=disk --segmented-compute on --max-vram <6|8> --batched-cfg off` for heavy/dual-expert video models on UMA or `<24 GiB` VRAM, eliminating Vulkan `ErrorOutOfDeviceMemory` staging buffer failures.
- **Intel Arc Vulkan `conv3d` Frame-0 Scanlines & Video Thumbnails**: Added `--conv-direct auto,vae=off` for Vulkan Wan video pipelines and prioritized decoded middle keyframes for sharp thumbnails in RIFE `.mp4` mode.
- **True 4-Step Distilled LightX2V Wan 2.2 Parameters**: Corrected `wan2.2-t2v-a14b-lightning-4step` and `wan2.2-i2v-a14b-lightning-4step` to `recommended_steps: 2`, `recommended_high_noise_steps: Some(2)` (4 total steps instead of 16 CFG passes), `recommended_cfg: 1.0`, `recommended_flow_shift: Some(5.0)`, and exact verified file sizes (`613,518,320` B).

## [0.4.2] - 2026-12-28

**4-Step Lightning LoRA Accelerator Packs, Model Trust & Security Shield, Foundation vNext, AI Video Workbench, VLM + MCP, and Pro Studio Toolbox (`P1–P3`)**: brings all milestones since `v0.2.4` together into a single release.

### Added
- **4-Step Lightning LoRA 1-Click Accelerator Packs (`v0.4.2`)**:
  - Added 6 official Git LFS SHA-256-pinned accelerator packs (`Qwen-Image-2.1`, `Qwen-Image-Edit-2511`, `Qwen-Image-2512`, `SDXL`, and `Wan 2.2` dual-expert) from `lightx2v` / `ByteDance` with strict Qwen sub-family isolation, `SecurityGate` verified installation, **Accelerator Packs** management card, and a **4-Step Turbo** toggle in `StudioPromptBar`.
  - Measured on Zenbook Arc 140T: `sd-cli` `351.49s -> 64.03s` (`5.49x`), `sd-server` **`52.28s`** (`6.72x`), instruction edit `372.4s -> 146.24s` (`2.55x`), and live `1024x1024` 4-step generation in `141.28s` with zero striping.
- **Model Trust & Security Shield (`v0.4.1`)**:
  - Added secure-by-default 5-layer zero-Python, zero-telemetry protection: source trust tiers & spoofing detection, extension whitelist & path sanitization, GGUF bounds & `chat_template` injection/nesting-depth scanning, ONNX `external_data` path traversal protection, streaming official Git LFS SHA-256 verification, safe chat-template override, and MCP risk escalation.
- **Foundation vNext (`v0.4`)**:
  - **Phase 1 Core Infrastructure**: Added `probe_cli_capabilities`, VLM `image_url`-first payloads with paste-time prewarm (`47.9–53.0s -> 0.90s`), 20 ms `TokenCoalescer`, parallel MCP tool execution, `ResourceGovernor`, `ExecutionBackend` + `smoke_probe()`, and modular decomposition of core runtime files.
  - **Phase 2 Speed & Control Weapons**: Added `ThinkingBudget` (`Auto / Off / Concise / Deep`), 8 GiB LRU multi-project NVMe KV cache pool (`0007_kv_cache_and_perf.sql`), GPU shader/graph cache persistence, optional startup prewarm (default off), `OptimalVariantResolver` transparent fit reasons (`BEST_*` in `PreFlightPreviewModal`), SQLite `perf_profiles` + Windows Hard Page Fault Swap Guard, `sd-cli` attention selection (`diffusion=sage` on CUDA/ROCm, `off,diffusion=flash` on Vulkan), universal 18 MB zero-Python RIFE ONNX (`Off/2x/3x`) frame interpolation, native Windows Media Foundation H.264 `.mp4` muxer, dual-expert `TurboLora` slots, and empirical `DFlash/MTP` hardware-class ratio guard.
- **Route C (`v0.2.5` AI Video Workbench — T2V / I2V, `Video` Domain & Live Video Rankings)**:
  - **Pure Core Video Profiles & DTOs (`crates/openloom-core`)**: Added `StudioPromptMode::Video`, `StudioGenerateVideoRequest`, optional video defaults (`default_frames`, `default_fps`, `max_safe_frames_uma`, `default_flow_shift`) on `StudioModelProfile` covering `Wan 2.2 TI2V 5B`, `Wan 2.2 A14B MoE`, `Wan 2.1 I2V 14B`, and `LTX-2 19B`, plus `RankedVideoRaw` / `RankedVideoItem` and `RankingsSnapshot.video` (`#[serde(default)]`).
  - **Live LMArena Video Rankings (`scripts/sync-rankings.mjs` + `data/rankings.json`)**: Synced official `text_to_video`, `image_to_video`, and `video_edit` Parquet datasets (`6` closed-source baselines + `4` open-weight video entries: `MiniMax H3`, `HunyuanVideo 1.5`, `LTX-2 19B`, `Wan 2.2 A14B MoE`) with real Elo numbers and `—` for missing sub-arenas.
  - **Verified Ungated Video Model Catalog (`studio/catalog/registry.rs`)**: Added `wan2.2-ti2v-5b-q4`, `wan2.2-t2v-a14b-q4` (`LowNoise` + `HighNoise`), and `wan2.1-i2v-14b-q4` (`clip_vision_h`) with shared `umt5-xxl-encoder-Q4_K_M.gguf` and isolated `wan2.2_vae.safetensors` vs `wan_2.1_vae.safetensors`.
  - **Modular Video Runtime & IPC (`studio/video.rs`)**: Added `build_sdcpp_video_args` (`-M vid_gen`, `--vae-format wan`, `--vae-tiling`, `--temporal-tiling`, `--offload-to-cpu`, `-i` I2V), `run_generate_video` (GPU mutual exclusion, real-time `\r` progress, `.webm` storage + thumbnail + cleanup), `extract_video_frame_asset` (saves linked PNG frame with `parent_asset_id` lineage for downstream editing), `StudioPromptMode::Video` prompt enhancement, video `fs::copy` export, and Tauri commands `studio_generate_video` / `studio_extract_video_frame`.
  - **Normalized Video UI & 3-Locale i18n**: Expanded **Models** switcher to `LLM | Image & Edit | Video` with `VideoRankingsBoard` (matching the 8-column geometry) and video search placeholder; added `VideoPlayerStage.tsx` (2-row non-overlapping controls, loop, `0.5x/1x/1.5x` speed, **Extract Frame** to edit, Save As, Open Folder), duration badge on `LibraryGrid` video thumbnails, compact T2V/I2V video controls (`480p/720p`, `2s/4s/5s`, `16/24 fps`) in `StudioPromptBar` hiding image-only controls when a video model is active, and hardware risk confirmation modal.
- **Route B (`v0.3.0` Foundation): VLM (`mmproj`) Multimodal Chat & Sandboxed Stdio MCP Client**:
  - **Auto-Paired VLM Vision (`mmproj`)**: Added pure-core filename detector & sibling projector matcher (`crates/openloom-core/src/vision.rs`), `LaunchPlan.mmproj_path`, `RuntimeStatus.supports_vision`, `MessageRecord.attachments`, automatic `--mmproj` emission in `planner/mod.rs` with legacy flag-strip fallback (`engine/llamacpp.rs`), and standalone scan filtering in `hub/scanner.rs`. Verified live on `Qwen3VL-8B-Instruct-Q4_K_M.gguf` + auto-paired `mmproj-Qwen3VL-8B-Instruct-F16.gguf` (`llama-server b13638` Vulkan: loaded in `18.52s`, `supports_vision=true`, prefill `242 tok @ 24.5 t/s`, decode `42 tok @ 12.3 t/s`, peak VRAM `9,447 MB`, accurately describing portrait attire and solid blue background).
  - **Multimodal Chat Attachments**: Validated image attachments (`≤ 4` images, `≤ 8 MiB` each), persisted via SQLite migration `0006_vlm_and_mcp.sql` (`messages.attachments_json`), formatted as OpenAI `image_url` multipart arrays when `supports_vision` is true, and added attach button, `Ctrl+V` paste, drag-drop, `> 1 MiB` canvas resize (`1280px` JPEG `0.88`), thumbnail chips, vision-unsupported notice, and `Vision (mmproj)` badge in `LaunchCard`.
  - **Sandboxed Stdio JSON-RPC 2.0 MCP Client**: Pure-core command validation & tool-name qualifier (`crates/openloom-core/src/mcp.rs`), SQLite `mcp_servers` table (`store/mcp.rs`), zero-dependency newline-delimited JSON-RPC 2.0 stdio client with `ChildJobGuard` & `CREATE_NO_WINDOW` (`mcp/client.rs`), `McpManager` with explicit user approval (`mcp://approval-needed`, 120s oneshot, 30s tool timeout), 8 Tauri IPC commands (`src-tauri/src/commands/mcp.rs`), streaming `delta.tool_calls` accumulation + max-5-round tool loop emitting `chat://tool-event`, clean `disconnect_all()` on exit, `McpSettingsCard` in Settings, `ToolApprovalBanner` & `McpToolPopover` in Chat, and collapsible `ToolEventPill` in `MessageBubble`. Verified end-to-end against a real Node.js stdio MCP server (`deny` path + `approve` path `17 + 25 = 42`).
- **Pro Studio Toolbox (`P1` Offline OCR, `P2` GFPGAN Face Restore & `P3` AI Seamless Text Replace / Retouch Presets)**:
  - **P1 Offline Text Extraction (`PP-OCRv4 ONNX`, ~15.6 MB)**: Pure-core DBNet box extraction, reading-order sort, and CTC greedy decoding (`crates/openloom-core/src/ocr.rs`); runtime `SWHL/RapidOCR` ONNX (`ocr.rs`) running recognition on CPU to avoid DirectML dynamic-width shader recompilation (`2560×1600`, 44 lines: cold `3.90s`, warm **`1.99s`**, **8.0× faster** than DirectML `rec`); docked `228px` `OcrSidePanel` with percentage-aligned canvas bounding boxes, hover/click sync, copy line/all, and TXT export.
  - **P2 Portrait Face Restoration (`YuNet + GFPGAN v1.4 ONNX`)**: Pure-core YuNet stride decoder, NMS, Umeyama 5-point similarity alignment, bilinear affine warp, and soft-box feathered compositing (`crates/openloom-core/src/face_restore.rs`); runtime static `640×640` YuNet (CPU) + `GFPGAN v1.4` (DirectML with CPU fallback; `413×531` portrait cold `2.22s`, warm **`482 ms`** with natural skin tones); upgraded `UpscaleSidePanel` (`Upscale | Face Restore` tabs, `65% / 85% / 100%` blend strength, optional auto 2x Real-ESRGAN chaining).
  - **P3 AI Seamless Text Replace & 1-Click Retouch Presets**: Pure prompt builder (`retouchPresets.ts`) + inline `Inpaint | Text Replace` switcher inside `StudioPromptBar` annotate mode + docked `RetouchPresetsSidePanel` (`Old Photo Restore`, `Colorize B&W`, `Remove Watermarks`) with honest edit-model guidance.
  - Raised `ONNX_POOL_MAX_SESSIONS` from `3` to `5`, added `AppError::NoFaceDetected`, reported all 5 Studio engines (`sd.cpp`, `onnx`, `realesrgan`, `ocr`, `face_restore`) in **Hardware & Engines**, and synced 3-locale i18n parity.

### Fixed
- Fixed `Qwen-Image-2.1` BF16 VAE `--vae-tiling` white-stripe artifacts in `acceleration.rs` and `sd-server` JSON `"lora"` protocol handling in `sd_server/args.rs`.
- Prevented `sd.cpp` model-loading tqdm bars from jumping generation progress prematurely to `92%` (`studio/sdcpp.rs`), and fixed `SamplingPopover` label wrapping (`max-w-[500px]`).
- Positioned `McpToolPopover` and `SamplingPopover` above `ToolApprovalBanner` in `ChatPage` to prevent popover occlusion during active tool approvals, and centralized the UI version badge (`src/core/version.ts`).
- Constrained side-panel Studio canvas viewport with explicit `aspect-ratio` wrapper and `overflow-hidden` so canvas images never overlap the top `EditToolbar` or bottom action bar while keeping OCR bounding boxes pixel-tight.
- Tightened `RetouchPresetsSidePanel` spacing so all cards and tips fit cleanly at `1280×800` without scrolling.

## [0.2.4] - 2026-12-27

**Universal Speed Engine, Dual-Brain, NVMe Stretch MoE & Offline ID Photo Studio**: ships Phases S1–S3 hardware-class acceleration, **NVMe Stretch (`NvmeStretchMoE`)** unlocking 80B–120B sparse MoE models beyond physical RAM (`--load-mode mmap` + `--cpu-moe` + asymmetric `q8_0/q4_0` KV), **Fast + Deep Dual-Brain** routing (`openloom/auto`, `fast`, `deep`), auto-paired speculative decoding with 15-second `llama-bench` auto-calibration, Windows Commit Limit Guard, **Offline ID Photo Studio (P0)**, foundational Studio edit/outpaint strategy fixes, modular codebase decomposition, and zero native `<select>` Bento controls.

### Added
- **Phase S2 & S3 Differentiated Speed Engine**:
  - **Windows Commit Limit Guard**: Probes real OS commit limits via `GlobalMemoryStatusEx` and warns (`WARN_COMMIT_LIMIT`) before launching models exceeding available RAM + pagefile headroom.
  - **Zero-Allocation GGUF Tokenizer Parsing & Speculative Decoding Auto-Pairing**: Reads `tokenizer.ggml.model` and `tokenizer.ggml.tokens` array length with zero heap allocation, pairs compatible local drafters (`draft-dflash2`, `draft-eagle3`, `draft-mtp`, `draft-dflash`, and `draft-simple` guarded to `≥ 7 GiB` targets to prevent slowdowns on compact 4B models), wires `--spec-*` / `-md` / `-ngld` with legacy fallback stripping, and adds toggle + explicit drafter selectors in `LaunchCard` and `ExpertDrawer`.
  - **MoE Hybrid Expert Cache (Discrete GPU Only)**: Enables `--moe-cache-mib` + `--moe-cache-cpu-share` automatically when experts spill to CPU on discrete GPUs; disables automatically on unified-memory iGPUs where RAM-to-RAM caching regressed prefill by 20–25%.
  - **15-Second `llama-bench` Auto-Calibration & `--slot-save-path` Disk Prefix Cache**: New **Hardware Speed Calibration** card in **Hardware & Engines** benchmarks `fa=0 f16`, `fa=1 f16`, and `fa=1 q8_0` locally and applies the fastest safe profile automatically when headroom is generous; persists prompt KV slots to `%LOCALAPPDATA%\OpenLoom\cache\slots`.
  - **Fast + Deep Dual-Brain Orchestrator (`openloom/auto`, `openloom/fast`, `openloom/deep`)**: Adds deterministic `HeuristicRoutingPolicy`, SQLite migration `0005_large_model_routing.sql`, Hot-Swap Handoff inside `RuntimeController`, virtual gateway aliases exposed on `/v1/models`, a **Dual-Brain Routing** card in Settings, and a `Fast | Auto | Deep` segmented pill in Chat.
  - **NVMe Stretch Tier (`NvmeStretchMoE`) for Ultra-Large Sparse MoE (80B–120B+)**: Unlocks `ExperienceRating::NvmeStretch` (violet badge + tooltips in **Models** & **Rankings**, included in `include_slow` filter) for sparse MoE models up to `2.5×` total RAM while keeping oversized Dense models (e.g., 70B) strictly `NotRecommended`; allows dynamic 3-bit quants (`UD-IQ3_*`, `UD-Q3_K_*`, `Q3_K_M`, `Q3_K_S`); checks Windows Commit Limit against private working memory (`non_expert + kv + compute`); skips discrete `--moe-cache-mib` during NVMe streaming; wires `--load-mode` with legacy flag-strip fallback. Locked empirically to **`--load-mode mmap` + `--cpu-moe`** (with asymmetric `q8_0/q4_0` KV) after 4-way Zenbook testing (`gemma-4-26B-A4B-it-UD-IQ4_XS.gguf`, 12.66 GiB, `llama-server b13638` Vulkan) proved `mmap + --cpu-moe` uses only **`+3.38 GiB`** Windows Commit (vs **`+11.28 GiB`** with `dio`) and beats `-ot` (`13.72s` vs `22.28s` load, `18.78` vs `3.39 t/s` prefill, `8.64` vs `8.08 t/s` decode).
  - **Studio 4-Step Lightning LoRA**: Detects matching 4-step Lightning/LCM LoRAs (`--lora-model-dir`) plus sequential 256 MiB hot-prefix warmup and thrashing detection helpers.
- **Universal Speed Engine (Phase S1)**:
  - Pure-core `HardwareClass` planner (`crates/openloom-core/src/acceleration.rs`) classifying `DiscreteCudaHigh`, `DiscreteGpuMid`, `UnifiedMemoryIgpu`, and `CpuOnly` machines with tailored `-b`/`-ub` batch defaults and Studio acceleration plans.
  - Sliding-Window Attention (`Gemma-2/3/4`, `Cohere2`, `SmolLM3`) auto-enables `--swa-full` so `llama.cpp` preserves `--cache-reuse` across multi-turn chats (with legacy flag-strip fallback); `fit.rs` prefers linear K-quants (`Q4_K_M`, `Q5_K_M`, `Q6_K`) over lookup-table `IQ4_*` on Vulkan/CPU when both fit with the same rating.
  - Pooled `OnnxSessionPool` (LRU max 3, 5-minute idle reaper, evicted on Studio GPU unload) and zero-bounds-check `as_chunks::<4>()` preprocessing for `RMBG-1.4` and `LaMa`.
  - Universal `sd.cpp` acceleration (`--cache-mode easycache|ucache` disabled on ≤6-step Turbo models to protect quality, `--backend te=cpu` for lightweight non-VL text encoders on UMA/mid-GPUs, `--vae-tiling` on ≥1MP or tight VRAM) and hot-resident `SdServerManager::edit_image` via `/v1/images/edits` with smooth `sd-cli` fallback.
- **Offline ID Photo Studio (v0.2.4 P0)**: Added 100% local `RMBG-1.4` ID photo generation (`crates/openloom-core/src/id_photo.rs`, 5 300-DPI presets including Taiwan 2-inch/1-inch, US Visa, and Resume, 4×6 print sheet layout, and bottom-flush shoulder cropping) hosted inside the pluggable `StudioToolPanelHost` side panel.
- **Normalized Bento Selection Controls**: Added reusable `SegmentedControl` and `field`-variant `SelectPopover` components, replacing all remaining native OS `<select>` dropdowns across Studio, Models, Chat, Hardware & Engines, and Settings (`0` raw `<select>` elements app-wide).
- **Unified Studio Local Engines Card**: Added a **Studio Local Engines** status table on **Hardware & Engines** backed by `studio_list_engine_statuses` (`sd.cpp`, `ONNX Runtime`, and `Real-ESRGAN`).
- **Declarative Studio Tool Registry**: Added `studioToolRegistry` so Studio canvas toolbar items are registered declaratively.

### Changed
- **Modular Architecture Decomposition**: Split monolithic Studio backend and frontend modules into single-responsibility packages (`studio/catalog/`, `studio/service/`, modular `src/core/ipc/*Client.ts`, and Zustand store slices in `src/features/studio/store/`) with zero behavioral regressions.

### Fixed
- **Foundational Studio Edit & Outpaint Routing**: Introduced `StudioEditStrategy` (`InstructionRefFullCanvas` vs `DiffusionMaskRoi`) so instruction-based models (`Qwen-Image-2.1`, `Qwen-Image-Edit`, `FLUX.2`, `Kontext`) run full-canvas `-r` edits without `--mask` and feather-composite masked pixels cleanly back; upgraded outpainting to use expanded-sides-only reflect padding with smoothstep feathering (`48px` overlap) and automatic routing from T2I selections (`Z-Image-Turbo`) to installed edit/hybrid models when available.
- **Finer Chunked Download Resume Granularity**: Lowered the multi-connection chunked downloader chunk size from `16 MiB` to `4 MiB` for 4× finer pause and restart resume persistence.
- **Thinking-Model Prompt Enhancer Compatibility**: Updated local LLM prompt enhancement to pass `enable_thinking: false`, `reasoning_budget: 0`, and `max_tokens: 1024`, and to reject empty or `<think>`-only outputs.
- **Cross-Page UI/UX Polish**: Improved disabled Send button states in Chat and Studio, `EditToolbar` active `aria-pressed` states, `LaunchCard` header and empty-state Model Hub shortcut, 2-state Light/Dark theme toggle, `DownloadQueue` empty-state CTA, `HardwareEnginesPage` Tauri environment guard, `SettingsPage` copy/layout alignment, and 3-locale terminology consistency.

## [0.2.3] - 2026-12-27

**Studio 2.0**: hot-resident `sd-server` acceleration with progressive live previews, unified bidirectional LLM/Studio GPU arbitration with automatic idle release, model capability labels & filters (`T2I` / `Edit` / `Hybrid`) with real `-r` reference image attachment, left-sidebar **Creation Sessions**, Canvas-native **Before vs After** edit decision controls, unified **Right Vertical Bento Side Panel (`228px`)**, redesigned **Local Annotate / LaMa Erase / Masked Inpaint** flow, and custom Bento prompt-bar popovers.

### Added
- **Hot-Resident `sd-server` Engine & Progressive Live Preview**:
  - New `SdServerManager` (`127.0.0.1:11437`) keeping Studio models warm across consecutive generations with `--mmap`, `--conv-direct auto`, `--conditioning-cache-size 16`, P-Core `-t`, and `--weight-residency-ttl` — probing `/v1/models`, nesting `<sd_cpp_extra_args>.sample_params` (`sample_steps`, `sample_method`, `guidance.txt_cfg`), logging structured timing metrics, and seamlessly falling back to `sd-cli`.
  - `sd-cli` runs with `--preview proj --preview-interval 1` streaming progressive base64 previews (`studio://job-preview`) directly into `GeneratingStage`.
- **Unified Bidirectional GPU Arbiter & Auto-Release**:
  - Starting an LLM automatically unloads any resident `sd-server` (and starting a heavy Studio job unloads idle `llama-server`).
  - Configurable `studio_idle_unload_minutes` in Settings (`Immediate` / `2m` / `5m` [default] / `10m` / `Never`), System Tray unload, and clean process exit termination.
  - Upgraded topbar GPU status pill showing `LLM · <model>`, `Studio · <model>` (with remaining idle countdown and 1-click GPU release button), or `Idle`.
- **Unified Right Vertical Side Panel (`228px`) & Single-Row Prompt Bar**:
  - Keeps the top single-row `EditToolbar` always visible for 1-click switching while moving active controls for **Annotate**, **Outpaint**, **Upscale** (with live output resolution readout), and **Quick Edit** into one docked right vertical Bento panel — freeing vertical canvas height and utilizing side space.
  - Isolated Studio canvas job events (`studio://job-progress` / `done` / `error`) by active `jobId` so background Model Hub downloads never overwrite Studio progress, and formatted download byte counters as `MB / GB`.
- **Redesigned Local Annotate, LaMa Erase & Masked Inpaint Flow**:
  - Exact 1:1 `ResizeObserver`-fitted `MaskOverlay` canvas with solid opaque drawing buffer (rendered at CSS `opacity: 0.55`), scale-normalized brush size with live circular cursor, clean `Clear Mask` reset, and automatic prompt stash/restore on enter/exit.
  - Backend `decode_mask_base64` binarizes semi-transparent brush/box strokes to solid `255` (eliminating empty box masks and 45% ghosts), raises masked inpaint default denoise to `0.90`, and upscales small ROIs (`< 512px`) before `sd-cli` inference.
  - Dedicated bottom Local Edit bar clearly separating **Erase Object (LaMa)** and **Inpaint Region**, plus **Retry with Mask** inside the Before/After decision bar.
- **Model Capability Awareness & Honest Reference Images**:
  - Pure `classify_studio_capability` (`t2i` | `edit` | `hybrid`) exposed across `openloom-core`, Model Hub rankings/search/library, and Studio prompt bar.
  - Capability filter pills (`All | Text-to-Image | Instruction Edit | T2I + Edit`) inside `ImageRankingsBoard`.
  - Prompt bar stays single-row at `1280px`, auto-switches to an installed Edit/Hybrid model when entering edit mode, labels pure T2I editing honestly as **Img2Img** with a base-image thumbnail strip + quick denoise presets (`40% / 70% / 85%`) + direct **Install an Edit Model** link, keeps **Import / Replace Base** always visible, and shows **Reference Image** only when the active model natively supports `-r`.
- **Custom Bento `SelectPopover` & Active Quality Presets**:
  - Replaced native OS `<select>` menus in the Studio prompt bar with reusable dark/light Bento `SelectPopover` controls (`placement="top"`, right-alignment support).
  - Wired **Fast Draft / Balanced / High Quality** presets to real width, height, and step calculations.
- **Creation Sessions & Canvas Before/After Decision**:
  - New SQLite migration `0004_studio_sessions.sql` grouping creations and imported images into left-sidebar **Sessions** (aligned with Chat sidebar; empty sessions are automatically pruned, and deleting a session preserves its assets in Library).
  - Fixed `CompareInspector` split-slider, side-by-side, and hold-space alignment across 1x/2x/4x upscaled resolutions with explicit **Keep New**, **Retry with Mask**, and **Discard & Revert** actions (plus an unobtrusive **Previous Version** shortcut after accepting).
- **Developer Visual Verification Utilities**:
  - Added dev-only Vite browser preview fixture (`src/core/dev/previewFixture.ts`, stripped from production builds) and Windows desktop capture helper (`scripts/capture-window.ps1`).

## [0.2.2] - 2026-12-25

**Expanded Image Ecosystem, Normalized Model Hub & Studio Polish**: grows the Studio Catalog and live LMArena Image & Edit rankings board from 3 to **11 ungated, verified open-weight models** (14 Studio catalog kits), normalizes the Model Hub across domains, adds resumable Studio download startup hydration with full disk cleanup, and delivers live `sd-cli` progress & smarter GPU offloading.

### Added
- **8 New Verified Studio & LMArena Image/Edit Models (11 ranked total, 14 catalog kits)**:
  - `Qwen-Image-2.1` (Q4_K + Qwen3-VL-8B + mmproj + isolated v2.1 VAE)
  - `Qwen-Image-Edit (2511)` & `Qwen-Image (2512)` (reuse existing shared Qwen2.5-VL & VAE pool)
  - `FLUX.2 [klein] 4B` (Apache-2.0, 4-step, shares `Qwen3-4B` with Z-Image-Turbo) & `FLUX.2 [klein] 9B` (4-step, shares FLUX.2 VAE)
  - `FLUX.2 [dev]` (flagship dual-role model with Mistral Small 3.2 & FLUX.2 VAE)
  - `FLUX.1 Kontext [dev]` & `FLUX.1 [dev]` (reuse existing shared FLUX.1 companion pool)
  - Existing unranked Studio kits (`FLUX.1-schnell`, `SDXL 1.0`, `SDXL-Turbo`) remain inline at the bottom of the rankings table (`Classic` badge, `—` scores).
- **Dual-Role Instruction Editing**: `Qwen-Image-2.1` and all `FLUX.2` models route reference-image instructions through `-r` inside Studio editing.
- **Normalized Model Hub UI & Unified Download Lifecycle**:
  - Shared `EngineStatusToolbar` across both **LLM (`llama.cpp`)** and **Image & Edit (`stable-diffusion.cpp`)** Local Library tabs, with matching installed-model card headers.
  - Unified `DownloadQueue` row renderer across both domains with full lifecycle parity: **Pause / Resume / Cancel / Remove**, plus a 1-click **Clear Finished** button.
  - Unified 8-column `ModelRankingsBoard` geometry across both domains and **Active Download Status Sync (`downloadMatch.tsx`)** across Rankings, Remote Search, and Pre-Flight Preview modal (`Downloading %` / `Paused` / `View in Queue`).
- **Resumable Studio Startup Hydration & Full Temp Cleanup**:
  - Automatically restores unfinished Studio catalog and remote image downloads (via `.part.meta.json` & `.openloom_remote.json`) into the Download Queue as `Paused` after restarting OpenLoom.
  - Cancel / Remove cleans up `.part`, `.part.meta.json`, multi-shard LLM partials, incomplete primary files, empty folders, and unreferenced shared companions.
- **Studio UX Upgrades**:
  - Aspect-ratio proportional `GeneratingStage` preview replacing the empty canvas while generating, with model label, resolution, phase, step count, live elapsed timer, and Cancel button.
  - Locked prompt bar controls while a generation job is running, installed-only model dropdown (plus `+ Download more models...`), explicit **`New Image | Edit This`** toggle with session thumbnail filmstrip, **`Back to Canvas`** button in Library, and quick **Delete** actions on Canvas, Version History sidebar, and Library cards.

### Fixed
- **Live `sd-cli` Progress Streaming**: Parses both `\r` and `\n` output segments so step progress (`1/8..8/8`) and phases (`Loading model` -> `Generating` -> `Decoding VAE`) update in real time instead of stalling on carriage-return progress bars.
- **Smart GPU-Budget `--offload-to-cpu`**: Keeps compact LLM-encoded diffusion models (`Z-Image-Turbo`, `FLUX.2 [klein] 4B`, `Qwen-Image-2.1`) 100% GPU-accelerated on 16 GiB+ Arc/iGPU UMA while still automatically enabling `--offload-to-cpu` for 18+ GiB models.
- **Exact Image Installed Detection**: `match_installed_image` no longer lets `qwen-image` falsely match `qwen-image-2.1`, `qwen-image-2512`, or `qwen-image-edit`.

## [0.2.1] - 2026-12-25

**Best Models for Your PC**: hardware-aware LLM & Image model rankings directly inside `Models -> Discover` with zero telemetry and automatic static JSON sync.

### Added
- **Hardware-Aware Model Rankings Board (`LlmRankingsBoard` + `ImageRankingsBoard`)**:
  - Replaces the empty default state of `Models -> Discover` (for both `LLM` and `Image & Edit` domains) with ranked open-weight recommendations evaluated locally against your live hardware snapshot; typing a search query switches seamlessly to live search.
  - Parallel 3-score columns displaying official **LMArena Arena Score (Elo)** ratings (`Overall / Coding / Reasoning [Hard Prompts]` for LLMs and `Overall / T2I / Edit` for Image & Edit models), with hover tooltips explaining the source and unranked sub-arenas shown as `—`.
  - 3-tier hardware scope switcher: `Fast / Smooth` (default), `Include Slow` (reveals stretch-RAM & MoE `mmap` models), and `All Models`.
  - Optional `Show closed-source baselines` toggle populated automatically with the top proprietary model per lab from LMArena (`lmarena-ai/leaderboard-dataset`) rendered as muted reference rows.
  - Automatically picks the optimal GGUF quantization for your machine per ranked model, flags `NEW` entries, shows `Use` / `Installed` for models already present locally, and downloads via the free multi-connection accelerator.
- **Zero-Telemetry Official LMArena Auto-Sync**:
  - Canonical `data/rankings.json` bundled for instant offline display, refreshed from GitHub at most once per 24h (`%LOCALAPPDATA%\OpenLoom\rankings_cache.json`) with zero hardware info sent outbound.
  - Weekly GitHub Actions sync workflow (`update-rankings.yml` & `scripts/sync-rankings.mjs`) parses official `lmarena-ai/leaderboard-dataset` Parquet snapshots (`text`, `text_to_image`, `image_edit`) via pure-JS `hyparquet` and live-verifies Hugging Face GGUF filenames, shards, and sizes.

### Fixed
- **Rust 1.101 Clippy Compatibility**: Replaced `unwrap_or_else` with `unwrap_or` in `crates/openloom-runtime/src/chat/mod.rs` so GitHub Actions CI passes on Rust `1.101+`.

## [0.2.0] - 2026-12-25

**OpenLoom Local Studio & Free Multi-Connection Downloader**: conversational local image creation, editing, upscaling, redesigned Model Hub, and zero-server-cost parallel model downloads — with zero Python and zero telemetry.

### Added
- **Free Multi-Connection Chunked Download Accelerator**:
  - 100% free, zero-server-cost HTTP Range parallel chunking (`16 MiB` dynamic work-stealing chunks) shared by both LLM Hub and Local Studio.
  - Configurable `1 / 4 / 8 / 12` parallel connections in Settings (default `8`), with CDN redirect resolution, same-origin token leak protection, chunk-level pause/resume persistence (`.part.meta.json`), signed URL refresh on `401`/`403`, and automatic `429`/`503` concurrency backoff.
- **Unified Studio Workspace (Bento UI, Zero Emojis)**:
  - Single collapsible `240px` sidebar combining **Version History** lineage thumbnails and **Collections** synced 1:1 with real local folders (rename, safe delete moving assets back to Inbox, reveal in Explorer).
  - Zero-occlusion canvas with drag-and-drop & `Ctrl+V` clipboard import, bottom conversational prompt bar with 5 editing modes, upward 2-tier parameters popover, and slide-over asset detail drawer with Remix Recipe and tags.
  - Added automated `pnpm check:emoji` guard enforced locally and in GitHub Actions CI.
- **Model Hub UX Redesign & Hardware Intelligence**:
  - Persistent Hardware Budget Banner with 1-click refresh, RAM-constrained hint, and safe read-only **RAM Usage Inspector** (`get_top_memory_processes`) showing top memory-consuming user apps.
  - Single-row navigation (`Local Library` / `Discover` / `Downloads`) paired with domain switcher (`LLM` / `Image & Edit`), unified Download Queue across LLM & Studio, shared companion pool + auto-pairing, and Chinese-friendly image model search.
  - Realistic 4-tier L1 fit rating (`Fast` / `Smooth` / `Usable (Slow)` with reclaimable-RAM & MoE `mmap` support / `Not Recommended`), Portal hover tooltips for Quant / Architecture / Rating, fixed-width aligned tables, and 1-click empty-filter rescue button.
  - Pure-transparent full-bleed woven logo & multi-size Windows app icons (`16–256px`).
- **Instant Local Editing & Zero-Drift Compositing (Pure Rust)**:
  - Pure Rust quick-edit (aspect crop, resize, background fill, PNG/JPG/WebP compression) with no external binaries required.
  - ROI-cropped mask processing with separable 2D Gaussian feathering and bit-for-bit preservation of unmasked pixels.
  - Center-subject restoration for AI Outpainting.
- **Dynamic ONNX DirectML/CPU Tools (`ort`, telemetry disabled)**:
  - One-click background removal (`briaai/RMBG-1.4`) and ~1s magic eraser (`Carve/LaMa-ONNX`) via dynamically loaded `onnxruntime.dll` (DirectML GPU acceleration with automatic CPU fallback and explicit `.with_telemetry(false)`).
- **Super-Resolution & Batch Queue**:
  - Hot-pluggable `realesrgan-ncnn-vulkan` supporting Photo / Anime / Fast presets, 2× / 4× scaling (native 4× downscaled to exact 2× via Lanczos3 for `x4plus`), offline `.zip` import, and sequential batch processing with cancel support.
- **Hot-Pluggable `stable-diffusion.cpp` Image & Edit Pipelines**:
  - Text-to-image, image-to-image, **`Qwen-Image-Edit`** full-image & dual-reference instruction editing, masked zero-drift local editing, and interactive AI **Outpainting** (`16:9` / `9:16` / `1:1` / `4:3` / custom edge handles).
  - `Models -> Image & Edit Models` catalog (6 curated open-source families annotated with local hardware fit) plus read-only ComfyUI / WebUI folder scanner.
  - Local LLM prompt enhancer and **VRAM mutual exclusion** (`studio_auto_unload_llm`) that safely unloads idle `llama-server` before heavy Studio jobs and rejects with `ERR_RUNTIME_BUSY` during active chat streams.
- **3-Mode Before/After Compare Inspector**:
  - Split slider, synchronized Zoom + Pan side-by-side view, and Hold-Space toggle with cutout preview background swatches.
- **Studio Settings & Asset Protocol**:
  - Configurable `studio_root` library directory and `studio_auto_unload_llm` toggle in Settings, plus Tauri `protocol-asset` support for instant local media preview.

### Fixed
- **Hardened GGUF Discovery & Pre-Launch Safety**:
  - Filters non-standalone auxiliary GGUFs (versioned drafters `Dflash2` / `MTP*` / `Draft*` / `Eagle*` / `Medusa*`, `engram` tables, `patch` / `DenseOnly` files, `< 50 MiB` stubs, and incomplete multi-shard sets) during search and blocks them pre-launch with detailed diagnostics.
  - Expanded quantization label recognition (`UD-*`, `SMX*`, bare K-quants, hyphenated/compact forms, `FP8` / `MXFP4`) and eliminated `UNKNOWN` quant score inflation.
- **Clean Packaging**: Keeps Windows x64 installers lean (`~6.0 MiB` NSIS / `~8.7 MiB` MSI) by downloading optional engines and weights on demand into `%LOCALAPPDATA%\OpenLoom\engines\`.

## [0.1.1] - 2026-12-24

Brand polish, company About card, and documentation update.

### Added
- **Official 45° Flat Woven Brand Logo**: Pure-vector SVG logo (`assets/brand/openloom-logo.svg`), seamless `512×512` PNG, updated multi-size Windows `icon.ico` (`16–256px`), `32×32` & `128×128` app icons, and matching in-app `<OpenLoomLogo />` titlebar mark.
- **About OpenLoom Card (Settings)**: Added a dedicated 3-locale card displaying version `v0.1.1`, `Apache-2.0`, **Tradex CO., LTD. (躍創科技股份有限公司)** publisher attribution, website, GitHub, email, and phone.
- **Compact Hero Banner, Screenshots & Guides**: Added `1280×360` Retina README banner, `1280×640` GitHub Social Preview banner, 8 auto Light/Dark Retina screenshots, Traditional/Simplified Chinese & English READMEs with FAQ/SEO optimization, and 3 practical user guides (`guides/`).

### Fixed
- **API Gateway Card Alignment**: Top-aligned `CopyConfigCard` content so shorter config cards (e.g. `CC Switch`) no longer leave empty vertical gaps.

## [0.1.0] - 2026-12-24

Initial public open-source release by **Tradex CO., LTD. (躍創科技股份有限公司)**.

### Added
- **Hardware-Aware Auto-Tiering Engine**:
  - Windows DXGI GPU probing distinguishing dedicated VRAM vs. WDDM shared system memory.
  - Real-time system-wide GPU VRAM usage telemetry via Win32 PDH (`AdapterLuid`).
  - Intel hybrid CPU P-Core detection (`GetLogicalProcessorInformationEx`) with dual-threading (`-t` / `-tb`) and adaptive batch sizing (`-b` / `-ub`).
  - Automatic MoE hybrid offloading (`--n-cpu-moe N`), Flash Attention (`-fa on`), KV cache quantization (`q8_0`), model golden sampling profiles, and two-stage OOM fallback state machine.
  - Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) ensuring zero orphaned `llama-server` processes.
- **Hot-Pluggable `llama.cpp` Engine Manager**:
  - Fetch official GitHub releases with SHA-256 checksum verification, multi-version activation/rollback, and offline `.zip` import modal.
- **Zero-Copy Model Hub & Pre-Flight Fit**:
  - Read-only mounting of local `.gguf` folders plus automatic discovery of existing **Ollama** and **LM Studio** models.
  - Concurrent search across **HuggingFace**, **`hf-mirror`**, and **ModelScope** with repo-grouped single-row aligned variant tables, auxiliary GGUF filtering (`mmproj`, `imatrix`, `projector`, `clip`, `vocab`), and resumable sharded downloads with ETA & error display.
  - 3-stage **L2 HTTP Range Pre-Flight Fit** (`256 KiB → 2 MiB → 8 MiB`) to inspect exact remote GGUF headers before downloading.
- **Dual-Theme Bento Desktop UI**:
  - Unified `48px` frameless custom titlebar with native-feel drag, double-click maximize/restore, window controls, Light/Dark/System themes, and full `zh-TW` / `zh-CN` / `en-US` i18n.
  - Zero-occlusion Chat Studio with collapsible **Projects / Groups** sidebar (drag-and-drop, inline move menu, per-project default System Prompt inheritance, `ON DELETE SET NULL` safety), thinking-block folding, dual-theme syntax-highlighted code blocks, upward Sampling popover, slide-over Engine Logs & Runtime drawers, and live TTFT / Prefill / Decode / VRAM telemetry.
  - Redesigned symmetrical **Hardware & Engines** overview with `ArcGauge`, `BarcodeTickMeter`, tabbed engine manager, and 3-second Quick Local Benchmark.
- **Harness-Grade Local API Gateway**:
  - Unified localhost Axum server (`http://127.0.0.1:11435`) supporting OpenAI (`/v1/chat/completions`, `/v1/completions`, `/v1/embeddings`, `/v1/models`) and Anthropic Messages (`/v1/messages` with `tools`, `tool_use`, `tool_result`, and `thinking` SSE translation).
  - Auto-Wake on incoming API requests, idle VRAM auto-unload countdown, optional API key auth, CORS preflight, and one-click snippets for **OpenCode**, **CC Switch**, **Magpie**, and **Cursor**.
- **Desktop Quality of Life & Open-Source Readiness**:
  - System Tray residency (`Show` / `Unload Model` / `Quit`), single-instance guard, optional local-only HuggingFace token, zero-telemetry rolling logs, CI workflow, and Windows x64 NSIS/MSI release workflow.
