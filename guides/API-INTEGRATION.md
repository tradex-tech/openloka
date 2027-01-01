# Local API Gateway Integration Guide

OpenLoka runs a unified localhost API gateway at **`http://127.0.0.1:11435`** supporting both **OpenAI** and **Anthropic Messages** protocols simultaneously.

## Supported Endpoints

| Protocol | Endpoints |
| :--- | :--- |
| **OpenAI Compatible** | `GET /v1/models`, `POST /v1/chat/completions`, `POST /v1/completions`, `POST /v1/embeddings` |
| **Anthropic Messages** | `POST /v1/messages` (supports `tools`, `tool_choice`, `tool_use`, `tool_result`, and `thinking` SSE streaming) |

## Dual-Brain Virtual Model Aliases

Once you assign a **Fast** and **Deep** model in **Settings → Dual-Brain Routing**, `GET /v1/models` exposes three virtual aliases that work seamlessly on both `/v1/chat/completions` and `/v1/messages`:

| Alias | Routing Behavior |
| :--- | :--- |
| `openloka/auto` | Deterministic heuristic router dispatches simple prompts to **Fast** and complex reasoning / refactoring prompts to **Deep** (with automatic Hot-Swap Handoff on 16–32 GB laptops) |
| `openloka/fast` | Always routes to your configured **Fast** resident model |
| `openloka/deep` | Always routes to your configured **Deep** model |
| `openloka/embed` | Serves 384-dim L2-normalized multilingual embeddings (`IBM Granite-Embedding-97M-Multilingual-R2 INT8`, `Apache-2.0`) on `POST /v1/embeddings` (`float` or `base64`) via CPU P-Cores with **zero GPU VRAM contention** |

## Recommended Background Settings

1. Open **Settings** (top-right gear icon) → enable **Minimize to System Tray on Close** so OpenLoka stays quietly ready in the background.
2. Open **API Gateway** → enable **Auto-Wake model when Harness / API sends a request**.
3. Set **Idle Auto-Unload** (e.g. `10` minutes) so VRAM/RAM is automatically released when you finish coding.
4. *(Optional)* Configure an API Key if you want token authentication even on localhost.

---

## One-Command Terminal Launch (PowerShell & Bash / WSL)

OpenLoka's **API Gateway** tab generates ready-to-paste **1-click terminal launch commands** (including an optional **Small-Context Lean Mode** for 8K–16K laptop context windows) — no Python wrapper required. With **Auto-Wake** enabled, OpenLoka automatically bootstraps `llama.cpp` and loads your model on the first request.

### Claude Code (`claude`)

**Windows PowerShell:**
```powershell
$env:ANTHROPIC_BASE_URL='http://127.0.0.1:11435'; $env:ANTHROPIC_AUTH_TOKEN='openloka-local'; $env:ANTHROPIC_MODEL='openloka/auto'; claude --model 'openloka/auto'
```

**Bash / WSL / macOS (with Small-Context Lean Mode):**
```bash
ANTHROPIC_BASE_URL='http://127.0.0.1:11435' ANTHROPIC_AUTH_TOKEN='openloka-local' ANTHROPIC_MODEL='openloka/auto' claude --model 'openloka/auto' --tools 'Bash,Read,Edit,Write,Glob,Grep'
```

### OpenAI Codex CLI (`codex`)

**Windows PowerShell:**
```powershell
$env:OPENAI_BASE_URL='http://127.0.0.1:11435/v1'; $env:OPENAI_API_KEY='openloka-local'; codex -m 'openloka/auto' -c 'model_providers.openloka={name="OpenLoka",base_url="http://127.0.0.1:11435/v1",env_key="OPENAI_API_KEY",wire_api="chat"}' -c 'model_provider="openloka"'
```

### OpenCode CLI (`opencode`)

**Windows PowerShell:**
```powershell
$env:OPENCODE_CONFIG_CONTENT='{"provider":{"openloka":{"npm":"@ai-sdk/openai-compatible","name":"OpenLoka Local","options":{"baseURL":"http://127.0.0.1:11435/v1","apiKey":"openloka-local"},"models":{"Qwen3-8B-Q4_K_M":{"name":"Qwen3-8B-Q4_K_M"}}}}}'; opencode -m 'openloka/Qwen3-8B-Q4_K_M'
```

---

## Tool Setup Snippets

OpenLoka's **API Gateway** page also provides **1-click copy buttons** pre-filled with your current port, key, and active model.

### OpenCode (`opencode.json`)

```json
{
  "$schema": "https://opencode.ai/config.json",
  "provider": {
    "openloka": {
      "npm": "@ai-sdk/openai-compatible",
      "name": "OpenLoka Local",
      "options": {
        "baseURL": "http://127.0.0.1:11435/v1",
        "apiKey": "openloka-local"
      },
      "models": {
        "Qwen3-8B-Q4_K_M": {
          "name": "Qwen3-8B-Q4_K_M"
        }
      }
    }
  }
}
```

### CC Switch / Claude Code (Anthropic Messages)

Point the Anthropic base URL to **`http://127.0.0.1:11435`** (without `/v1` — the client appends `/v1/messages`):

```json
{
  "ANTHROPIC_BASE_URL": "http://127.0.0.1:11435",
  "ANTHROPIC_AUTH_TOKEN": "openloka-local",
  "ANTHROPIC_MODEL": "Qwen3-8B-Q4_K_M"
}
```

### Cursor (OpenAI Override)

1. Open **Cursor Settings → Models**.
2. Enable **Override OpenAI Base URL** and set:
   ```text
   http://127.0.0.1:11435/v1
   ```
3. Set **OpenAI API Key** to `openloka-local` (or your configured key).
4. Add your loaded model name (matching `GET /v1/models`).

### Quick `curl` Smoke Test

```bash
curl http://127.0.0.1:11435/v1/chat/completions \
  -H "Content-Type: application/json" \
  -d '{
    "model": "Qwen3-8B-Q4_K_M",
    "messages": [{ "role": "user", "content": "Say hi in one sentence." }]
  }'
```
