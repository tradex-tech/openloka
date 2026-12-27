import type {
  McpServerConfig,
  McpServerStatus,
  McpToolInfo,
} from "@/core/types/ipc";
import { callIpc } from "./invoke";

export const mcpClient = {
  mcpListServers(): Promise<McpServerConfig[]> {
    return callIpc<McpServerConfig[]>("mcp_list_servers");
  },
  mcpUpsertServer(config: McpServerConfig): Promise<McpServerConfig> {
    return callIpc<McpServerConfig>("mcp_upsert_server", { config });
  },
  mcpDeleteServer(serverId: string): Promise<void> {
    return callIpc<void>("mcp_delete_server", { serverId });
  },
  mcpConnectServer(serverId: string): Promise<McpServerStatus> {
    return callIpc<McpServerStatus>("mcp_connect_server", { serverId });
  },
  mcpDisconnectServer(serverId: string): Promise<void> {
    return callIpc<void>("mcp_disconnect_server", { serverId });
  },
  mcpListStatuses(): Promise<McpServerStatus[]> {
    return callIpc<McpServerStatus[]>("mcp_list_statuses");
  },
  mcpListTools(): Promise<McpToolInfo[]> {
    return callIpc<McpToolInfo[]>("mcp_list_tools");
  },
  mcpResolveToolApproval(approvalId: string, approved: boolean): Promise<boolean> {
    return callIpc<boolean>("mcp_resolve_tool_approval", { approvalId, approved });
  },
};
