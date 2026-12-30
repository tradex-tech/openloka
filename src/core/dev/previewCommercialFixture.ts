import type { NavId } from "@/app/navRegistry";
import {
  DEFAULT_RUNTIME_CONTEXT,
  useRuntimeContextStore,
} from "@/features/settings/useRuntimeContextStore";

const OEM_SAMPLE_LOGO_SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none"><rect x="3" y="3" width="26" height="26" rx="7" fill="#0f172a" stroke="#38bdf8" stroke-width="2"/><path d="M10 21L16 10L22 21H18.5L16 16.2L13.5 21H10Z" fill="#38bdf8"/></svg>`;

export function applyCommercialPreview(
  tab: string,
  state: string,
  setActiveNav: (nav: NavId) => void,
): boolean {
  if (state === "enterprise_locked") {
    useRuntimeContextStore.setState({
      hydrated: true,
      context: {
        brand: DEFAULT_RUNTIME_CONTEXT.brand,
        entitlements: {
          edition: "enterprise",
          licenseState: { status: "valid" },
          licensedTo: "Tradex Legal & Compliance Division",
          maxSeats: 150,
          expiresAtMs: 1_924_905_600_000,
          enterprisePolicyEnabled: true,
          sharedKbEnabled: true,
          complianceAuditEnabled: true,
          whiteLabelEnabled: false,
        },
        effectivePolicy: {
          ...DEFAULT_RUNTIME_CONTEXT.effectivePolicy,
          allowRemoteDownloads: false,
          requireSha256: true,
          allowUnverifiedLocalModels: false,
          forceRagStrictGrounding: true,
          mcpPolicy: "disabled",
          gatewayPolicy: "loopback_require_key",
          auditDetailLevel: "metadata_only",
          hiddenNavTabs: ["studio", "benchmark"],
        },
        lockedKeys: [
          { key: "allowRemoteDownloads", source: "os_group_policy", reason: null },
          { key: "forceRagStrictGrounding", source: "os_group_policy", reason: null },
          { key: "mcpPolicy", source: "os_group_policy", reason: null },
          { key: "gatewayPolicy", source: "enterprise_policy_file", reason: null },
          { key: "hiddenNavTabs", source: "enterprise_policy_file", reason: null },
        ],
        knowledgeSources: [
          {
            sourceId: "shared:legal-2026",
            label: "企業法務標準合約規範庫",
            kind: "shared_read_only",
            docCount: 48,
            totalEstimatedTokens: 92_400,
            embeddingModelId: "granite-embedding-97m-r2-int8",
            embeddingDim: 384,
            compatibility: "compatible",
            version: "2026.4",
            readOnly: true,
            originPath: "\\\\nas\\legal\\contracts_2026.loka-kb",
          },
        ],
      },
    });
    setActiveNav(tab === "chat" ? "chat" : "settings");
    return true;
  }

  if (state === "oem_branded") {
    useRuntimeContextStore.setState({
      hydrated: true,
      context: {
        brand: {
          ...DEFAULT_RUNTIME_CONTEXT.brand,
          brandId: "apex-aipc",
          productName: "Apex AI Workstation",
          publisherName: "Apex Industrial Systems Inc.",
          websiteUrl: "https://apex-workstation.example",
          repositoryUrl: null,
          supportEmail: "support@apex-workstation.example",
          supportPhone: "+1-800-555-0199",
          copyrightNotice: "Copyright © 2026 Apex Industrial Systems Inc.",
          licenseLabel: "Commercial OEM Edition",
          customLogoSvg: OEM_SAMPLE_LOGO_SVG,
          bundleIdentifier: "com.apex.aiworkstation",
          dataDirName: "ApexAIWorkstation",
          policyRegistryKey: "ApexAIWorkstation",
          virtualModelNamespace: "apex",
          showCommunityLinks: false,
          enableLegacyOpenloomMigration: false,
        },
        entitlements: {
          edition: "oem",
          licenseState: { status: "valid" },
          licensedTo: "Apex AI PC Preload",
          maxSeats: null,
          expiresAtMs: null,
          enterprisePolicyEnabled: true,
          sharedKbEnabled: true,
          complianceAuditEnabled: false,
          whiteLabelEnabled: true,
        },
        effectivePolicy: {
          ...DEFAULT_RUNTIME_CONTEXT.effectivePolicy,
          showCommunityLinks: false,
          hiddenNavTabs: ["benchmark"],
        },
        lockedKeys: [],
        knowledgeSources: [],
      },
    });
    setActiveNav(tab === "settings" ? "settings" : "chat");
    return true;
  }

  return false;
}
