import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { arenaClient } from "./arenaClient";
import { chatClient } from "./chatClient";
import { isAppErrorPayload } from "./invoke";
import { mcpClient } from "./mcpClient";
import { modelsClient } from "./modelsClient";
import { ragClient } from "./ragClient";
import { studioClient } from "./studioClient";
import { systemClient } from "./systemClient";

export { isAppErrorPayload };

/**
 * Thin unified IPC barrel preserving 100% backwards compatibility while keeping
 * hardware, models, chat, mcp, and studio clients modular under `src/core/ipc/`.
 */
export const tauriClient = {
  ...systemClient,
  ...modelsClient,
  ...chatClient,
  ...arenaClient,
  ...mcpClient,
  ...ragClient,
  ...studioClient,
  listen<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      return Promise.resolve(() => {});
    }
    return listen<T>(event, (e) => handler(e.payload));
  },
};
