import type { StudioAcceleratorPack } from "@/core/types/ipc";

/**
 * Strictly mirrors Rust `openloka_core::accelerator_pack_matches_family`,
 * guaranteeing zero cross-architecture bleed between Qwen sub-families.
 */
export function acceleratorPackMatchesFamily(
  packTargetFamily: string,
  modelFamily: string,
): boolean {
  const p = packTargetFamily.trim().toLowerCase().replaceAll("_", "-");
  const m = modelFamily.trim().toLowerCase().replaceAll("_", "-");
  if (p === m) return true;
  if (p === "qwen-image-2.1") {
    return m.includes("qwen-image-2.1") || m.includes("qwen-image-2-1");
  }
  if (p === "qwen-image-edit-2511") {
    return m.includes("qwen-image-edit-2511");
  }
  if (p === "qwen-image-2512") {
    return m.includes("qwen-image-2512");
  }
  if (p === "sdxl") {
    return (
      m === "sdxl" ||
      m.startsWith("sdxl-") ||
      m.includes("juggernaut-xl") ||
      m.includes("realvisxl")
    );
  }
  if (p === "wan2.2-t2v-a14b") {
    return (
      (m.includes("wan2.2") || m.includes("wan-2.2")) &&
      (m.includes("t2v") || (m.includes("a14b") && !m.includes("i2v")))
    );
  }
  if (p === "wan2.2-i2v-a14b") {
    return (m.includes("wan2.2") || m.includes("wan-2.2")) && m.includes("i2v");
  }
  return false;
}

export function findAcceleratorPackForFamily(
  packs: ReadonlyArray<StudioAcceleratorPack>,
  modelFamily: string,
): StudioAcceleratorPack | undefined {
  return packs.find((pack) => acceleratorPackMatchesFamily(pack.targetFamily, modelFamily));
}
