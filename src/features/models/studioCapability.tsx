import { useTranslation } from "react-i18next";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import type { StudioModelCapability, StudioModelRole } from "@/core/types/ipc";

/**
 * Mirrors `openloka_core::classify_studio_capability` for instant client-side labeling
 * and filtering across Model Hub rankings, remote search, local library, and Studio.
 */
export function getStudioModelCapability(
  family: string,
  role?: StudioModelRole | string,
): StudioModelCapability {
  const key = family.toLowerCase();
  if (
    key.includes("qwen-image-2.1") ||
    key.includes("qwen_image_2.1") ||
    key.includes("flux2") ||
    key.includes("flux-2")
  ) {
    return "hybrid";
  }
  if (
    role === "edit" ||
    key.includes("qwen-image-edit") ||
    key.includes("qwen_image_edit") ||
    key.includes("kontext")
  ) {
    return "edit";
  }
  return "t2i";
}

const CAP_STYLES: Record<StudioModelCapability, string> = {
  t2i: "border-sky-500/30 bg-sky-500/10 text-sky-600 dark:text-sky-400",
  edit: "border-violet-500/30 bg-violet-500/10 text-violet-600 dark:text-violet-400",
  hybrid: "border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400",
};

interface StudioCapabilityBadgeProps {
  capability: StudioModelCapability;
  withTooltip?: boolean;
}

export function StudioCapabilityBadge({
  capability,
  withTooltip = true,
}: StudioCapabilityBadgeProps) {
  const { t } = useTranslation();
  const label = t(`studio.capability.${capability}`);
  const badge = (
    <span
      className={`inline-flex items-center whitespace-nowrap rounded-full border px-2 py-0.5 text-[10px] font-medium ${CAP_STYLES[capability]}`}
    >
      {label}
    </span>
  );
  if (!withTooltip) return badge;
  return (
    <InfoTooltip
      title={label}
      body={t(`studio.capabilityHelp.${capability}`)}
    >
      {badge}
    </InfoTooltip>
  );
}
