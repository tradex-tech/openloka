import { create } from "zustand";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  McpServerConfig,
  McpServerStatus,
  McpToolApprovalRequest,
  McpToolInfo,
} from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";

interface McpStoreState {
  servers: McpServerConfig[];
  statuses: McpServerStatus[];
  tools: McpToolInfo[];
  pendingApprovals: McpToolApprovalRequest[];
  busyServerId: string | null;
  error: string | null;
  loadAll: () => Promise<void>;
  upsertServer: (config: McpServerConfig) => Promise<McpServerConfig | null>;
  deleteServer: (serverId: string) => Promise<void>;
  connectServer: (serverId: string) => Promise<boolean>;
  disconnectServer: (serverId: string) => Promise<void>;
  resolveApproval: (approvalId: string, approved: boolean) => Promise<void>;
  initApprovalListener: () => Promise<() => void>;
}

export const useMcpStore = create<McpStoreState>((set, get) => ({
  servers: [],
  statuses: [],
  tools: [],
  pendingApprovals: [],
  busyServerId: null,
  error: null,

  loadAll: async () => {
    if (!isTauriRuntime()) return;
    try {
      const [servers, statuses, tools] = await Promise.all([
        tauriClient.mcpListServers(),
        tauriClient.mcpListStatuses(),
        tauriClient.mcpListTools(),
      ]);
      set({ servers, statuses, tools, error: null });
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    }
  },

  upsertServer: async (config) => {
    if (!isTauriRuntime()) return null;
    try {
      const saved = await tauriClient.mcpUpsertServer(config);
      await get().loadAll();
      return saved;
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
      return null;
    }
  },

  deleteServer: async (serverId) => {
    if (!isTauriRuntime()) return;
    set({ busyServerId: serverId, error: null });
    try {
      await tauriClient.mcpDeleteServer(serverId);
      await get().loadAll();
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    } finally {
      set({ busyServerId: null });
    }
  },

  connectServer: async (serverId) => {
    if (!isTauriRuntime()) return false;
    set({ busyServerId: serverId, error: null });
    try {
      await tauriClient.mcpConnectServer(serverId);
      await get().loadAll();
      return true;
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
      await get().loadAll();
      return false;
    } finally {
      set({ busyServerId: null });
    }
  },

  disconnectServer: async (serverId) => {
    if (!isTauriRuntime()) return;
    set({ busyServerId: serverId, error: null });
    try {
      await tauriClient.mcpDisconnectServer(serverId);
      await get().loadAll();
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    } finally {
      set({ busyServerId: null });
    }
  },

  resolveApproval: async (approvalId, approved) => {
    set((s) => ({
      pendingApprovals: s.pendingApprovals.filter((a) => a.approvalId !== approvalId),
    }));
    if (!isTauriRuntime()) return;
    try {
      await tauriClient.mcpResolveToolApproval(approvalId, approved);
    } catch {
      // ignore if timed out
    }
  },

  initApprovalListener: async () => {
    if (!isTauriRuntime()) return () => {};
    try {
      return await tauriClient.listen<McpToolApprovalRequest>(
        "mcp://approval-needed",
        (req) => {
          set((s) => ({
            pendingApprovals: s.pendingApprovals.some((a) => a.approvalId === req.approvalId)
              ? s.pendingApprovals
              : [...s.pendingApprovals, req],
          }));
        },
      );
    } catch {
      return () => {};
    }
  },
}));
