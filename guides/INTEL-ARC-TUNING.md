# Intel Arc & MoE Laptop Tuning Guide

OpenLoka is specifically tuned for everyday hybrid laptops — especially **Intel Core Ultra + Intel Arc iGPUs** with **32GB system RAM**.

## Why Intel Arc Laptops Behave Differently

Unlike discrete GPUs with dedicated GDDR6, Intel Arc integrated GPUs draw from **shared system RAM** managed by Windows WDDM:

- Windows defaults to exposing roughly **50%–57%** of total RAM as shared GPU memory (e.g., `~17.9 GiB` on a `32 GiB` laptop).
- Hybrid CPUs mix fast **P-Cores** (Performance) with slower **E-Cores** (Efficiency). Putting decode threads on E-Cores stalls token generation.
- OpenLoka probes both values automatically using **DXGI**, **PDH**, and **`GetLogicalProcessorInformationEx`**.

## Default Optimizations Applied Automatically

| Setting | What OpenLoka Sets | Why It Matters |
| :--- | :--- | :--- |
| **Backend** | `Vulkan` | Best stability and throughput on Intel Arc iGPUs |
| **Decode Threads (`-t`)** | `pCoreCount` (e.g. `6` on Ultra 9 285H) | Avoids E-Core synchronization stalls during decode |
| **Batch Threads (`-tb`)** | `physicalCores` (e.g. `16`) | Uses all physical cores during prompt prefill |
| **Flash Attention (`-fa on`)** | Enabled | Reduces KV memory overhead and speeds up long contexts |
| **KV Cache Quant** | `q8_0` | Cuts KV cache RAM ~47% vs `f16` with negligible quality loss |
| **Batch Sizing (`-b / -ub`)** | `1024 / 256` (on Unified Memory iGPUs) | Empirically +9.4% prefill & +4% decode faster than `512` on Arc UMA |
| **SWA Full Cache (`--swa-full`)** | Auto-enabled on `Gemma-2/3/4`, `Cohere2`, `SmolLM3` | Preserves `--cache-reuse` across multi-turn chats on sliding-window models |
| **Disk Prefix Cache (`--slot-save-path`)** | `%LOCALAPPDATA%\OpenLoka\cache\slots` | Persists reusable KV prompt prefixes on disk across sessions |
| **Linear K-Quant Preference** | Prefers `Q4_K_M` / `Q5_K_M` / `Q6_K` over `IQ4_*` | Linear K-quants sustain ~40% higher effective bandwidth than lookup-table `IQ4_*` on Vulkan/Arc |
| **Windows Commit Limit Guard** | Probes `GlobalMemoryStatusEx` | Warns (`WARN_COMMIT_LIMIT`) before launching models exceeding available RAM + pagefile |
| **Slot Prompt Caching** | `--cache-reuse 256` | Cuts repeated prompt prefill latency in multi-turn chats |

## Running 30B MoE Models Smoothly on 32GB RAM

A **Mixture-of-Experts (MoE)** model like `Qwen3-Coder-30B-A3B` (`UD-Q4_K_XL`, ~16.5 GiB) only activates ~3B parameters per token. Instead of crashing with OOM or dropping to pure CPU:

1. OpenLoka keeps attention layers, shared layers, and as many routed experts as safely fit inside your Intel Arc GPU pool.
2. Only the excess expert layers are pinned to fast system RAM via **`--n-cpu-moe N`**.
3. If an unexpected allocation spike triggers OOM, OpenLoka's **2-level fallback state machine** automatically retries with tighter KV cache / more CPU MoE layers.

> **Tip**: Always click **Preview** (L2 Pre-Flight) in **Models → Discover & Pre-Flight** before downloading large MoE models. OpenLoka reads only ≤ 8 MiB of the remote GGUF header and shows the exact `--n-cpu-moe` count for your machine.

## Running 80B–120B Sparse MoE (`NVMe Stretch`)

For sparse MoE models exceeding physical RAM (up to **`2.5×` total RAM**), OpenLoka unlocks the violet **`NVMe Stretch`** rating instead of blocking them as *Not Recommended* (oversized **Dense** models such as 70B Dense remain *Not Recommended* due to SSD bandwidth physics):

- Empirically locked to **`--load-mode mmap` + `--cpu-moe` + asymmetric `q8_0/q4_0` KV** (skipping discrete `--moe-cache-mib`).
- On a 32 GB Intel Arc laptop (`gemma-4-26B-A4B`, 12.66 GiB), `mmap + --cpu-moe` keeps routed experts file-backed (consuming only **`+3.38 GiB`** Windows Commit vs **`+11.28 GiB`** with DirectIO/`dio`) while loading **38.4% faster** and prefilling **5.5× faster** than regex `-ot` overrides.
- Ensure sufficient free NVMe disk space and OS commit headroom before launching ultra-large MoE models.

## Optional: Raise Shared GPU Memory Override (Windows)

On supported Intel Core Ultra systems:

1. Open **Intel Graphics Software**.
2. Go to **Graphics → Shared GPU Memory Override**.
3. Increasing the ceiling allows larger dense models (e.g. `14B Q4_K_M` or `27B IQ4_XS`) to stay fully inside the iGPU acceleration pool while leaving enough headroom for Windows.
   - Always leave at least **5–6 GiB** of free RAM for the OS and browser.

## Verify Your Real Numbers

- Run the **15-Second Hardware Speed Calibration** (`llama-bench`) card in **Hardware & Engines** to benchmark `fa=0 f16`, `fa=1 f16`, and `fa=1 q8_0` locally and automatically apply the fastest safe profile.
- After starting a model, click **Hardware & Engines → Run 3s Benchmark** to measure deterministic **Prefill (`tok/s`)**, **Decode (`tok/s`)**, **TTFT (`ms`)**, **Peak VRAM**, and **Peak RAM** on your actual hardware.
