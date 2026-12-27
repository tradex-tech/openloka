import type { StudioQualityPreset } from "@/core/types/ipc";
import { aspectRatioToSize, type StudioAspectRatio } from "../studioUtils";
import type { StudioModelPresetOption } from "./types";

export const STUDIO_MODEL_PRESETS: ReadonlyArray<StudioModelPresetOption> = [
  {
    family: "qwen-image-2.1",
    label: "Qwen-Image-2.1",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image-edit-2511",
    label: "Qwen-Image-Edit 2511",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image-2512",
    label: "Qwen-Image 2512",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux2-klein-4b",
    label: "FLUX.2 [klein] 4B",
    steps: 4,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux2-klein-9b",
    label: "FLUX.2 [klein] 9B",
    steps: 4,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux2-dev",
    label: "FLUX.2 [dev]",
    steps: 20,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux1-kontext-dev",
    label: "FLUX.1 Kontext [dev]",
    steps: 20,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux1-dev",
    label: "FLUX.1 [dev]",
    steps: 20,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image",
    label: "Qwen-Image",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image-edit",
    label: "Qwen-Image-Edit",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux1-schnell",
    label: "FLUX.1-schnell",
    steps: 4,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "z-image-turbo",
    label: "Z-Image-Turbo",
    steps: 8,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "sdxl-turbo",
    label: "SDXL Turbo",
    steps: 4,
    cfg: 1.0,
    sampler: "euler_a",
    supportsNegative: false,
  },
  {
    family: "sdxl",
    label: "SDXL 1.0",
    steps: 25,
    cfg: 6.5,
    sampler: "euler_a",
    supportsNegative: true,
  },
];

function roundTo64(value: number, min: number, max: number): number {
  const rounded = Math.round(value / 64) * 64;
  return Math.max(min, Math.min(max, rounded));
}

export function computeQualityParams(
  family: string,
  ratio: StudioAspectRatio,
  preset: StudioQualityPreset,
): { width: number; height: number; steps: number } {
  const base = aspectRatioToSize(ratio);
  const modelPreset = STUDIO_MODEL_PRESETS.find((p) => p.family === family);
  const baseSteps = modelPreset?.steps ?? 8;

  if (preset === "fast") {
    return {
      width: roundTo64(base.width * 0.75, 512, 1344),
      height: roundTo64(base.height * 0.75, 512, 1344),
      steps: Math.max(4, Math.round(baseSteps * 0.75)),
    };
  }
  if (preset === "high") {
    return {
      width: roundTo64(base.width * 1.125, 512, 1344),
      height: roundTo64(base.height * 1.125, 512, 1344),
      steps: baseSteps <= 4 ? 8 : Math.min(40, Math.round(baseSteps * 1.5)),
    };
  }
  return { width: base.width, height: base.height, steps: baseSteps };
}

export function isInstructionEditFamily(family: string, role?: string): boolean {
  const f = family.toLowerCase();
  return (
    role === "edit" ||
    f.includes("qwen-image-edit") ||
    f.includes("qwen_image_edit") ||
    f.includes("qwen-image-2.1") ||
    f.includes("qwen_image_2.1") ||
    f.includes("flux2") ||
    f.includes("flux-2") ||
    f.includes("kontext")
  );
}
