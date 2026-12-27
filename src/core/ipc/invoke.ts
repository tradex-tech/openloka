import { invoke } from "@tauri-apps/api/core";
import type { AppErrorPayload } from "@/core/types/ipc";

export function normalizeError(err: unknown): AppErrorPayload {
  if (typeof err === "object" && err !== null && "code" in err && "message" in err) {
    const e = err as { code: unknown; message: unknown; detail?: unknown };
    return {
      code: String(e.code),
      message: String(e.message),
      detail: e.detail !== undefined && e.detail !== null ? String(e.detail) : null,
    };
  }
  return {
    code: "ERR_INTERNAL",
    message: err instanceof Error ? err.message : String(err),
    detail: null,
  };
}

export async function callIpc<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    throw normalizeError(err);
  }
}

export function isAppErrorPayload(err: unknown): err is AppErrorPayload {
  return typeof err === "object" && err !== null && "code" in err && "message" in err;
}
