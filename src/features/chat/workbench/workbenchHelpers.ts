import { GIB } from "@/core/components/format";
import type { ModelRecord } from "@/core/types/ipc";

export const PLACEMENT_LABEL_KEY: Record<string, string> = {
  uma_direct: "lanes.placement.umaDirect",
  full_gpu: "lanes.placement.fullGpu",
  hybrid_moe: "lanes.placement.hybridMoe",
  nvme_stretch: "lanes.placement.nvmeStretch",
  cpu_only: "lanes.placement.cpuOnly",
};

export function predictPlacementKey(
  model: ModelRecord,
  gpuBudgetBytes: number,
  ramTotalBytes: number,
): string {
  if (gpuBudgetBytes <= 0) return "lanes.placement.cpuOnly";
  const overhead = 1.5 * GIB;
  const need = model.fileSizeBytes + overhead;
  if (need <= gpuBudgetBytes) return "lanes.placement.umaDirect";
  if (model.isMoe && ramTotalBytes > 0 && need > ramTotalBytes - 4 * GIB) {
    return "lanes.placement.nvmeStretch";
  }
  if (model.isMoe) return "lanes.placement.hybridMoe";
  if (ramTotalBytes > 0 && need <= ramTotalBytes - 4 * GIB) {
    return "lanes.placement.fullGpu";
  }
  return "lanes.placement.hybridMoe";
}

export function buildRecommendedSpecs(gpuBudgetBytes: number, ramTotalBytes: number) {
  const effective = Math.max(gpuBudgetBytes, ramTotalBytes > 8 * GIB ? ramTotalBytes - 6 * GIB : 0);
  if (effective >= 20 * GIB) {
    return [
      { label: "26B–32B MoE · UD-IQ4_XS / Q4_K_M", noteKey: "workbench.specTierHighPrimary" },
      { label: "8B–14B Dense · Q4_K_M / Q6_K", noteKey: "workbench.specTierHighFast" },
    ];
  }
  if (effective >= 10 * GIB) {
    return [
      { label: "8B–14B Dense · Q4_K_M", noteKey: "workbench.specTierMidPrimary" },
      { label: "4B Dense · Q4_K_M", noteKey: "workbench.specTierMidFast" },
    ];
  }
  return [
    { label: "4B Dense · Q4_K_M", noteKey: "workbench.specTierLowPrimary" },
    { label: "1.5B–3B Dense · Q4_K_M", noteKey: "workbench.specTierLowFast" },
  ];
}
