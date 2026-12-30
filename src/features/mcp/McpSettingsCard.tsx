import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Plug, Plus, Trash2, Unplug, Wrench } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { PolicyManagedBadge } from "@/core/components/PolicyManagedBadge";
import type { McpServerConfig } from "@/core/types/ipc";
import {
  findPolicyLock,
  useRuntimeContextStore,
} from "@/features/settings/useRuntimeContextStore";
import { useMcpStore } from "./useMcpStore";

function splitArgs(raw: string): string[] {
  const result: string[] = [];
  const regex = /"([^"]*)"|'([^']*)'|(\S+)/g;
  let match: RegExpExecArray | null;
  while ((match = regex.exec(raw)) !== null) {
    result.push(match[1] ?? match[2] ?? match[3]);
  }
  return result;
}

export function McpSettingsCard() {
  const { t } = useTranslation();
  const {
    servers,
    statuses,
    busyServerId,
    error,
    loadAll,
    upsertServer,
    deleteServer,
    connectServer,
    disconnectServer,
  } = useMcpStore();

  const [showForm, setShowForm] = useState(false);
  const [name, setName] = useState("");
  const [command, setCommand] = useState("");
  const [argsDraft, setArgsDraft] = useState("");
  const [autoApprove, setAutoApprove] = useState(false);
  const mcpPolicy = useRuntimeContextStore((s) => s.context.effectivePolicy.mcpPolicy);
  const lockedKeys = useRuntimeContextStore((s) => s.context.lockedKeys);
  const mcpLock = findPolicyLock(lockedKeys, "mcpPolicy");
  const mcpDisabled = mcpPolicy === "disabled";

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const statusMap = new Map(statuses.map((s) => [s.id, s]));

  const handleAdd = async () => {
    const trimmedName = name.trim();
    const trimmedCmd = command.trim();
    if (!trimmedName || !trimmedCmd) return;
    const cfg: McpServerConfig = {
      id: "",
      name: trimmedName,
      command: trimmedCmd,
      args: splitArgs(argsDraft),
      env: {},
      enabled: true,
      autoApprove,
    };
    const saved = await upsertServer(cfg);
    if (saved) {
      setName("");
      setCommand("");
      setArgsDraft("");
      setAutoApprove(false);
      setShowForm(false);
    }
  };

  return (
    <Card className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <Wrench className="h-4 w-4 shrink-0 text-[var(--accent)]" />
            <h3 className="text-sm font-semibold">{t("settings.mcpTitle")}</h3>
            {mcpLock && <PolicyManagedBadge source={mcpLock.source} />}
          </div>
          <p className="mt-0.5 text-xs text-[var(--text-muted)]">
            {mcpDisabled ? t("governance.mcpDisabledDesc") : t("settings.mcpDesc")}
          </p>
        </div>
        <Button size="sm" disabled={mcpDisabled} onClick={() => setShowForm((v) => !v)}>
          <Plus className="h-3.5 w-3.5" />
          {t("settings.mcpAddServer")}
        </Button>
      </div>

      {error && (
        <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
          {error}
        </div>
      )}

      {showForm && (
        <div className="space-y-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5 text-xs">
          <div className="grid gap-3 sm:grid-cols-2">
            <label className="space-y-1">
              <span className="block font-medium text-[var(--text-secondary)]">
                {t("settings.mcpName")}
              </span>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t("settings.mcpNamePlaceholder")}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
              />
            </label>
            <label className="space-y-1">
              <span className="block font-medium text-[var(--text-secondary)]">
                {t("settings.mcpCommand")}
              </span>
              <input
                type="text"
                value={command}
                onChange={(e) => setCommand(e.target.value)}
                placeholder="node / npx"
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
          </div>
          <label className="block space-y-1">
            <span className="block font-medium text-[var(--text-secondary)]">
              {t("settings.mcpArgs")}
            </span>
            <input
              type="text"
              value={argsDraft}
              onChange={(e) => setArgsDraft(e.target.value)}
              placeholder={t("settings.mcpArgsPlaceholder")}
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-xs"
            />
          </label>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <label className="inline-flex items-center gap-2 text-xs cursor-pointer text-[var(--text-secondary)]">
              <input
                type="checkbox"
                checked={autoApprove}
                onChange={(e) => setAutoApprove(e.target.checked)}
                className="accent-[var(--accent)]"
              />
              <span>{t("settings.mcpAutoApprove")}</span>
            </label>
            <div className="flex items-center gap-2">
              <Button size="sm" onClick={() => setShowForm(false)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                size="sm"
                disabled={!name.trim() || !command.trim()}
                onClick={() => void handleAdd()}
              >
                {t("common.save")}
              </Button>
            </div>
          </div>
        </div>
      )}

      {servers.length === 0 ? (
        <div className="rounded-xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 px-4 py-5 text-center text-xs text-[var(--text-muted)]">
          {t("settings.mcpEmpty")}
        </div>
      ) : (
        <div className="space-y-2">
          {servers.map((srv) => {
            const st = statusMap.get(srv.id);
            const connected = st?.connected ?? false;
            const busy = busyServerId === srv.id;
            return (
              <div
                key={srv.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3.5 py-2.5 text-xs"
              >
                <div className="min-w-0 flex-1 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span
                      className={`h-2 w-2 shrink-0 rounded-full ${
                        connected ? "bg-emerald-500" : "bg-[var(--text-muted)]/50"
                      }`}
                    />
                    <span className="truncate font-semibold text-[var(--text-primary)]">
                      {srv.name}
                    </span>
                    <Badge>
                      {connected
                        ? t("settings.mcpConnectedCount", { count: Number(st?.toolCount ?? 0) })
                        : t("settings.mcpDisconnected")}
                    </Badge>
                    {srv.autoApprove && (
                      <Badge className="border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300">
                        {t("settings.mcpAutoApproveShort")}
                      </Badge>
                    )}
                  </div>
                  <div className="truncate font-mono text-[11px] text-[var(--text-muted)]">
                    {srv.command} {srv.args.join(" ")}
                  </div>
                  {st?.lastError && (
                    <div className="break-words text-[11px] text-red-600 dark:text-red-400">
                      {st.lastError}
                    </div>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  {connected ? (
                    <Button
                      size="sm"
                      disabled={busy}
                      onClick={() => void disconnectServer(srv.id)}
                    >
                      <Unplug className="h-3.5 w-3.5" />
                      {t("settings.mcpDisconnect")}
                    </Button>
                  ) : (
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={busy}
                      onClick={() => void connectServer(srv.id)}
                    >
                      <Plug className="h-3.5 w-3.5" />
                      {t("settings.mcpConnect")}
                    </Button>
                  )}
                  <Button
                    variant="danger"
                    size="sm"
                    disabled={busy}
                    aria-label={t("common.delete")}
                    onClick={() => void deleteServer(srv.id)}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </Card>
  );
}
