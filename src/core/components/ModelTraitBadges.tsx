import { useTranslation } from "react-i18next";
import { Unlock } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import type { ModelTrait } from "@/core/types/ipc";

interface ModelTraitBadgesProps {
  traits?: ReadonlyArray<ModelTrait>;
  className?: string;
}

export function ModelTraitBadges({ traits, className = "" }: ModelTraitBadgesProps) {
  const { t } = useTranslation();

  if (!traits || traits.length === 0) return null;

  return (
    <>
      {traits.map((trait) => {
        if (trait === "uncensored") {
          return (
            <InfoTooltip
              key={trait}
              title={t("models.traits.uncensoredTitle")}
              body={t("models.traits.uncensoredDesc")}
            >
              <Badge
                className={`inline-flex cursor-help items-center gap-1 border-violet-500/30 bg-violet-500/12 text-violet-700 dark:text-violet-300 ${className}`}
              >
                <Unlock className="h-3 w-3 shrink-0" />
                <span>{t("models.traits.uncensored")}</span>
              </Badge>
            </InfoTooltip>
          );
        }
        return null;
      })}
    </>
  );
}
