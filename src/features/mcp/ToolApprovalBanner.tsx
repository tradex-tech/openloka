import { useTranslation } from "react-i18next";
import { Check, ShieldAlert, X } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import type { McpToolApprovalRequest } from "@/core/types/ipc";

interface ToolApprovalBannerProps {
  request: McpToolApprovalRequest;
  onApprove: () => void;
  onDeny: () => void;
}

function formatJson(raw: string): string {
  try {
    return JSON.stringify(JSON.parse(raw), null, 2);
  } catch {
    return raw;
  }
}

export function ToolApprovalBanner({ request, onApprove, onDeny }: ToolApprovalBannerProps) {
  const { t } = useTranslation();

  return (
    <div className="rounded-2xl border border-amber-500/40 bg-amber-500/10 p-3.5 text-xs">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="flex items-start gap-2 min-w-0">
          <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-amber-600 dark:text-amber-400" />
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5 font-semibold text-[var(--text-primary)]">
              <span>{t("chat.mcpApprovalTitle")}</span>
              <Badge>{request.serverName}</Badge>
              <span className="font-mono text-[var(--accent)]">{request.toolName}</span>
            </div>
            <p className="mt-0.5 text-[var(--text-secondary)]">
              {t("chat.mcpApprovalDesc")}
            </p>
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <Button size="sm" variant="danger" onClick={onDeny}>
            <X className="h-3.5 w-3.5" />
            {t("chat.mcpDeny")}
          </Button>
          <Button size="sm" variant="primary" onClick={onApprove}>
            <Check className="h-3.5 w-3.5" />
            {t("chat.mcpApprove")}
          </Button>
        </div>
      </div>
      <pre className="mt-2 max-h-28 overflow-auto rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 font-mono text-[11px] text-[var(--text-secondary)]">
        {formatJson(request.argumentsJson)}
      </pre>
    </div>
  );
}
