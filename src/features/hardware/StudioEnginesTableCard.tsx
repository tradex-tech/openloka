import { useTranslation } from "react-i18next";
import { Download, Sparkles } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import type { BackendKind, StudioEngineStatus } from "@/core/types/ipc";

interface StudioEnginesTableCardProps {
  recommendedBackend: BackendKind;
  studioEngines: StudioEngineStatus[];
  studioBusy: string | null;
  studioMsg: string | null;
  onInstallSdcpp: () => void;
  onInstallTool: (kind: "onnx" | "realesrgan") => void;
}

export function StudioEnginesTableCard({
  recommendedBackend,
  studioEngines,
  studioBusy,
  studioMsg,
  onInstallSdcpp,
  onInstallTool,
}: StudioEnginesTableCardProps) {
  const { t } = useTranslation();

  const studioEngineList: StudioEngineStatus[] =
    studioEngines.length > 0
      ? studioEngines
      : [
          {
            kind: "sd.cpp",
            installed: false,
            version: null,
            backend: recommendedBackend,
            binaryPath: null,
          },
          { kind: "onnx", installed: false, version: null, backend: null, binaryPath: null },
          {
            kind: "realesrgan",
            installed: false,
            version: null,
            backend: "vulkan",
            binaryPath: null,
          },
        ];

  const studioEngineMeta: Record<string, { label: string; backend: string; descKey: string }> = {
    "sd.cpp": {
      label: "stable-diffusion.cpp",
      backend: recommendedBackend.toUpperCase(),
      descKey: "engines.studioSdcppDesc",
    },
    onnx: {
      label: "ONNX Runtime",
      backend: "DirectML / CPU",
      descKey: "engines.studioOnnxDesc",
    },
    realesrgan: {
      label: "Real-ESRGAN",
      backend: "Vulkan",
      descKey: "engines.studioEsrganDesc",
    },
    ocr: {
      label: "PP-OCRv4 (OCR)",
      backend: "DirectML / NPU / CPU",
      descKey: "engines.studioOcrDesc",
    },
    face_restore: {
      label: "GFPGAN v1.4",
      backend: "DirectML / CPU",
      descKey: "engines.studioFaceRestoreDesc",
    },
  };

  const sdcppStatus = studioEngineList.find((e) => e.kind === "sd.cpp");

  return (
    <Card className="space-y-4 p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <Sparkles className="h-4 w-4 shrink-0 text-[var(--accent)]" />
            <h2 className="text-sm font-semibold text-[var(--text-primary)]">
              {t("engines.studioTitle")}
            </h2>
            {sdcppStatus?.installed && (
              <Badge className="border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                {sdcppStatus.version ?? "sd.cpp"}
                {sdcppStatus.backend ? ` · ${sdcppStatus.backend.toUpperCase()}` : ""}
              </Badge>
            )}
          </div>
          <p className="mt-1 text-xs text-[var(--text-muted)]">{t("engines.studioSubtitle")}</p>
        </div>
      </div>

      {studioMsg && (
        <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-2.5 text-xs text-[var(--text-secondary)]">
          {studioMsg}
        </div>
      )}

      <div className="overflow-x-auto rounded-xl border border-[var(--border-subtle)]">
        <table className="w-full border-collapse text-xs">
          <thead className="bg-[var(--bg-muted)]/70 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
            <tr>
              <th className="px-4 py-2.5 text-left font-medium">{t("engines.colEngine")}</th>
              <th className="px-4 py-2.5 text-left font-medium">{t("engines.colBackend")}</th>
              <th className="px-4 py-2.5 text-left font-medium">{t("engines.colPurposeOrPath")}</th>
              <th className="px-4 py-2.5 text-right font-medium">{t("engines.colStatus")}</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[var(--border-subtle)]">
            {studioEngineList.map((eng) => {
              const meta = studioEngineMeta[eng.kind] ?? {
                label: eng.kind,
                backend: (eng.backend ?? "cpu").toUpperCase(),
                descKey: "engines.studioSubtitle",
              };
              return (
                <tr key={eng.kind} className="transition hover:bg-[var(--bg-muted)]/40">
                  <td className="whitespace-nowrap px-4 py-3 font-semibold text-[var(--text-primary)]">
                    {meta.label}
                  </td>
                  <td className="px-4 py-3">
                    <Badge className="font-mono uppercase">
                      {eng.backend ? eng.backend.toUpperCase() : meta.backend}
                    </Badge>
                  </td>
                  <td className="max-w-[380px] truncate px-4 py-3 font-mono text-[11px] text-[var(--text-muted)]">
                    {eng.binaryPath ?? t(meta.descKey)}
                  </td>
                  <td className="whitespace-nowrap px-4 py-3 text-right">
                    {eng.installed ? (
                      <Badge className="border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                        {t("engines.activeBadge")}
                      </Badge>
                    ) : eng.kind === "sd.cpp" ? (
                      <Button
                        size="sm"
                        variant="primary"
                        disabled={studioBusy !== null}
                        onClick={onInstallSdcpp}
                      >
                        <Download className="h-3.5 w-3.5" />
                        {studioBusy === "sd.cpp" ? t("engines.fetching") : t("engines.install")}
                      </Button>
                    ) : eng.kind === "ocr" || eng.kind === "face_restore" ? (
                      <Badge className="border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)]">
                        {t("engines.studioAutoOnUse")}
                      </Badge>
                    ) : (
                      <Button
                        size="sm"
                        disabled={studioBusy !== null}
                        onClick={() => onInstallTool(eng.kind as "onnx" | "realesrgan")}
                      >
                        <Download className="h-3.5 w-3.5" />
                        {studioBusy === eng.kind
                          ? t("engines.fetching")
                          : t("engines.studioVerifyTool")}
                      </Button>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </Card>
  );
}
