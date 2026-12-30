import { useTranslation } from "react-i18next";
import { ExternalLink, ShieldCheck } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { BrandLogo } from "@/core/components/BrandLogo";
import { Card } from "@/core/components/Card";
import { APP_VERSION } from "@/core/version";
import { useRuntimeContextStore } from "./useRuntimeContextStore";

export function SettingsAboutCard() {
  const { t } = useTranslation();
  const brand = useRuntimeContextStore((s) => s.context.brand);
  const showCommunityLinks = useRuntimeContextStore(
    (s) => s.context.effectivePolicy.showCommunityLinks,
  );

  const isOfficial = brand.brandId === "openloka";

  return (
    <>
      <Card className="flex items-start gap-3 border-emerald-500/25 bg-emerald-500/6">
        <ShieldCheck className="mt-0.5 h-5 w-5 shrink-0 text-[var(--accent-emerald)]" />
        <div>
          <h3 className="text-sm font-semibold">{t("settings.privacyTitle")}</h3>
          <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
            {isOfficial
              ? t("settings.privacyDesc")
              : t("governance.oemPrivacyDesc", { product: brand.productName })}
          </p>
        </div>
      </Card>

      <Card className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <BrandLogo className="h-10 w-10 shrink-0" />
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                  {isOfficial
                    ? t("settings.aboutTitle")
                    : t("governance.aboutBrandTitle", { product: brand.productName })}
                </h3>
                <Badge className="font-mono">v{APP_VERSION}</Badge>
                <Badge>{brand.licenseLabel}</Badge>
              </div>
              <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
                {isOfficial ? t("settings.aboutPublisher") : brand.publisherName}
              </p>
            </div>
          </div>
        </div>

        <dl className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/45 text-xs">
          {brand.websiteUrl && (
            <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
              <dt className="text-[var(--text-muted)]">{t("settings.aboutWebsite")}</dt>
              <dd>
                <a
                  href={brand.websiteUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-1 font-medium text-[var(--accent)] hover:underline"
                >
                  {brand.websiteUrl}
                  <ExternalLink className="h-3 w-3" />
                </a>
              </dd>
            </div>
          )}

          {showCommunityLinks && brand.repositoryUrl && (
            <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
              <dt className="text-[var(--text-muted)]">{t("settings.aboutGithub")}</dt>
              <dd>
                <a
                  href={brand.repositoryUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-1 font-medium text-[var(--accent)] hover:underline"
                >
                  {brand.repositoryUrl.replace(/^https?:\/\//, "")}
                  <ExternalLink className="h-3 w-3" />
                </a>
              </dd>
            </div>
          )}

          {brand.supportEmail && (
            <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
              <dt className="text-[var(--text-muted)]">{t("settings.aboutEmail")}</dt>
              <dd>
                <a
                  href={`mailto:${brand.supportEmail}`}
                  className="font-mono font-medium text-[var(--accent)] hover:underline"
                >
                  {brand.supportEmail}
                </a>
              </dd>
            </div>
          )}

          {brand.supportPhone && (
            <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
              <dt className="text-[var(--text-muted)]">{t("settings.aboutPhone")}</dt>
              <dd className="font-mono tabular-nums font-medium text-[var(--text-primary)]">
                {brand.supportPhone}
              </dd>
            </div>
          )}

          <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
            <dt className="text-[var(--text-muted)]">
              {isOfficial
                ? t("settings.aboutLicense")
                : t("governance.aboutCommercialLicense")}
            </dt>
            <dd className="font-medium text-[var(--text-primary)]">{brand.licenseLabel}</dd>
          </div>
        </dl>

        <p className="text-[11px] text-[var(--text-muted)]">{brand.copyrightNotice}</p>
      </Card>
    </>
  );
}
