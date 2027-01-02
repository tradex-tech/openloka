import { create } from "zustand";
import { tauriClient } from "@/core/ipc/tauriClient";
import type {
  EffectivePolicy,
  PolicyLockEntry,
  RuntimeContextSnapshot,
} from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";

export const DEFAULT_RUNTIME_CONTEXT: RuntimeContextSnapshot = {
  brand: {
    brandId: "openloka",
    productName: "OpenLoka",
    publisherName: "躍創科技股份有限公司 / Tradex CO., LTD.",
    websiteUrl: "https://www.tradex-tech.com/",
    repositoryUrl: "https://github.com/tradex-tech/openloka",
    supportEmail: "service@tradex-tech.com",
    supportPhone: "+886-2-7742-0441 (02-7742-0441)",
    copyrightNotice: "Copyright © 2026-2027 Tradex CO., LTD. All rights reserved.",
    licenseLabel: "AGPL-3.0",
    customLogoSvg: null,
    bundleIdentifier: "com.tradex-tech.openloka",
    dataDirName: "OpenLoka",
    policyRegistryKey: "OpenLoka",
    defaultGatewayPort: 11435,
    virtualModelNamespace: "openloka",
    preloadedSeedDir: null,
    showCommunityLinks: true,
    enableLegacyOpenloomMigration: true,
  },
  entitlements: {
    edition: "community",
    licenseState: { status: "community_default" },
    licensedTo: null,
    maxSeats: null,
    expiresAtMs: null,
    enterprisePolicyEnabled: false,
    sharedKbEnabled: false,
    complianceAuditEnabled: false,
    whiteLabelEnabled: false,
  },
  effectivePolicy: {
    allowRemoteDownloads: true,
    allowedPublishers: [],
    requireSha256: false,
    allowUnverifiedLocalModels: true,
    forceRagStrictGrounding: false,
    mcpPolicy: "user_controlled",
    mcpAllowedCommands: [],
    gatewayPolicy: "loopback_optional_key",
    gatewayAllowedCorsOrigins: [],
    auditDetailLevel: "off",
    hiddenNavTabs: [],
    showCommunityLinks: true,
    sharedKbPaths: [],
  },
  lockedKeys: [],
  knowledgeSources: [],
};

export function findPolicyLock(
  lockedKeys: PolicyLockEntry[],
  key: string,
): PolicyLockEntry | undefined {
  return lockedKeys.find((entry) => entry.key === key);
}

export function isNavTabHidden(policy: EffectivePolicy, navId: string): boolean {
  const norm = navId.trim().toLowerCase();
  return policy.hiddenNavTabs.some((t) => t.trim().toLowerCase() === norm);
}

interface RuntimeContextState {
  context: RuntimeContextSnapshot;
  hydrated: boolean;
  activating: boolean;
  activationError: string | null;
  hydrateRuntimeContext: (projectId?: string | null) => Promise<void>;
  initContextListeners: () => Promise<() => void>;
  activateLicense: (payload?: string | null) => Promise<boolean>;
}

export const useRuntimeContextStore = create<RuntimeContextState>((set) => ({
  context: DEFAULT_RUNTIME_CONTEXT,
  hydrated: false,
  activating: false,
  activationError: null,

  hydrateRuntimeContext: async (projectId) => {
    if (!isTauriRuntime()) {
      set({ hydrated: true });
      return;
    }
    try {
      const snap = await tauriClient.getRuntimeContext(projectId ?? null);
      set({ context: snap, hydrated: true });
    } catch {
      set({ hydrated: true });
    }
  },

  initContextListeners: async () => {
    if (!isTauriRuntime()) return () => {};
    const unlisten = await tauriClient.listen<RuntimeContextSnapshot>(
      "runtime://context-changed",
      (snap) => {
        set({ context: snap, hydrated: true });
      },
    );
    return () => {
      unlisten();
    };
  },

  activateLicense: async (payload) => {
    set({ activating: true, activationError: null });
    try {
      if (!isTauriRuntime()) {
        set({ activating: false });
        return true;
      }
      const snap = await tauriClient.activateLicense(payload ?? null);
      set({ context: snap, activating: false, activationError: null });
      return true;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ activating: false, activationError: msg });
      return false;
    }
  },
}));
