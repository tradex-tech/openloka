import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { chatClient } from "./chatClient";
import { isAppErrorPayload } from "./invoke";
import { modelsClient } from "./modelsClient";
import { studioClient } from "./studioClient";
import { systemClient } from "./systemClient";

export { isAppErrorPayload };

/**
 * Thin unified IPC barrel preserving 100% backwards compatibility while keeping
 * hardware, models, chat, and studio clients modular under `src/core/ipc/`.
 */
export const tauriClient = {
  ...systemClient,
  ...modelsClient,
  ...chatClient,
  ...studioClient,
  listen<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
    return listen<T>(event, (e) => handler(e.payload));
  },
};
