# Quickstart Guide

Get OpenLoom running on Windows 10/11 (x64) in under 5 minutes.

## 1. Install OpenLoom

Download the latest release from **[GitHub Releases](https://github.com/tradex-tech/openloom/releases)**:

- **NSIS Installer (recommended)**: `OpenLoom_0.5.0_x64-setup.exe`
- **Enterprise MSI Installer**: `OpenLoom_0.5.0_x64_en-US.msi`

OpenLoom keeps its desktop shell lightweight by decoupling the `llama.cpp` inference binary from the installer.

## 2. Install or Import `llama.cpp`

1. Open the **Hardware & Engines** tab in the top navigation bar.
2. Check your detected GPU, WDDM shared memory limit, and recommended backend (`Vulkan`, `CUDA`, or `CPU`).
3. Click **Fetch Official Releases** → pick the matching build (e.g. `vulkan` for Intel Arc / AMD Radeon iGPUs, `cuda` for NVIDIA GPUs) → click **Install**.
   - OpenLoom verifies published SHA-256 digests automatically.
   - Behind a restricted network? Click **Import .zip** to load an official `llama.cpp` archive downloaded manually.
4. *(Optional)* Run the 15-second **Hardware Speed Calibration** (`llama-bench`) card on **Hardware & Engines** to benchmark `fa=0 f16`, `fa=1 f16`, and `fa=1 q8_0` locally and apply the fastest safe profile automatically.

## 3. Add Models (Zero-Copy or Remote Search)

Switch to the **Models** tab:

- **Option A — Reuse Local Models (Zero-Copy)**:
  - Click **Scan Local + Ollama / LM Studio** to auto-detect existing models without duplicating disk space.
  - Or click **Browse** → **Mount Folder** for any directory containing `.gguf` files.
  - Mounted directories are strictly **read-only** — removing a folder only removes the index entry.
- **Option B — Search & Pre-Flight Preview**:
  - Switch to **Discover & Pre-Flight** and choose a mirror (`HuggingFace`, `hf-mirror`, or `ModelScope`).
  - Click a scenario chip (*Daily Chat*, *Coding*, *Reasoning*, *Ultra-Light*) or type a model name.
  - Results are grouped by author/repository in a single-row table showing size, quant, hardware rating, fit score, and MoE tags.
  - Click **Preview** to run an **L2 Pre-Flight check** (reads only the remote GGUF header via HTTP Range, ≤ 8 MiB) before committing to a large download.

## 4. Start a Model from Any Page

Click the **Active Model Status Pill** in the top-right corner of the window:

1. Select a model.
2. Inspect the 3-segment memory allocation bar (`GPU / iGPU Pool`, `System RAM`, `OS Safety Reserve`).
3. *(Optional)* Enable **Speculative Decoding** auto-pairing (when a compatible local drafter exists) or expand **Expert Drawer** to override context length, KV cache type, `-ngl`, `--n-cpu-moe`, `-t` / `-tb`, or `-b` / `-ub`.
4. Click **Start Model**.
   - Once you configure a **Fast** and **Deep** model in **Settings → Dual-Brain Routing**, Chat also shows a **`Fast | Auto | Deep`** segmented pill for instant routing.

## 5. Organize Chats with Projects & Offline Knowledge Base (RAG)

In the **Chat** tab:

- Press **`Ctrl+B`** (or click the top-left toggle icon) to collapse/expand the sidebar.
- Click the **New Project** folder icon to group related chats together.
- **Drag and drop** any conversation into a project folder (or hover a row → move icon).
- Click **Knowledge** in the bottom composer toolbar to open the **Project Knowledge Base** drawer:
  - Import or sync enterprise files & folders (**PDF** including tables & scanned pages via built-in offline OCR, header-preserving **Excel `.xlsx/.csv`**, **Word `.docx`**, **Markdown**, and source code).
  - Retrieval and Cross-Encoder reranking run strictly on **CPU P-Cores (`0` GPU VRAM contention)** so your loaded LLM never unloads.
  - Toggle **Strict Grounding Mode** when auditing contracts or financials to block unsupported guesses, and click any inline `[S1]` badge or bottom source chip to inspect the full highlighted parent block.
- Each project can define a **Default System Prompt** inherited by every conversation inside it unless overridden.
- Deleting a project safely moves all its chats back to ungrouped **Chats** — nothing is lost.
- Press **`Ctrl+N`** anytime to start a new chat.

## 6. Local Studio 2.0 & Offline ID Photo Studio

Switch to the **Studio** tab for 100% local, zero-Python creative workflows:

- **Text-to-Image & Instruction Editing**: Install verified kits (`Qwen-Image-2.1`, `FLUX.2 [klein]`, `Z-Image-Turbo`) with hot-resident `sd-server` acceleration and automatic GPU arbitration with LLM chat.
- **Cutout & Offline ID Photo Studio**: Remove backgrounds locally with `RMBG-1.4`, crop 300-DPI presets (Taiwan 2-inch / 1-inch, US Visa, Resume) with solid or custom background colors, and export **4×6 print sheets** without ever uploading private photos.
- **Precision Edit Tools**: Local **LaMa** magic eraser, masked inpainting, single-side reflect-padded outpainting, and **Real-ESRGAN** 2x/4x upscaling.
