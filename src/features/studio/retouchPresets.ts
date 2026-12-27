export interface RetouchPreset {
  id: "old_photo_restore" | "colorize_bw" | "remove_watermark";
  titleKey: string;
  descKey: string;
  prompt: string;
  denoiseStrength: number;
}

export const RETOUCH_PRESETS: ReadonlyArray<RetouchPreset> = [
  {
    id: "old_photo_restore",
    titleKey: "studio.retouch.oldPhotoTitle",
    descKey: "studio.retouch.oldPhotoDesc",
    prompt:
      "Restore this old photograph: remove scratches, creases, dust spots, fading, and film grain while keeping the original people's identities, facial features, clothing, and period authenticity intact. Natural balanced tones, crisp sharp details.",
    denoiseStrength: 0.65,
  },
  {
    id: "colorize_bw",
    titleKey: "studio.retouch.colorizeTitle",
    descKey: "studio.retouch.colorizeDesc",
    prompt:
      "Colorize this black-and-white photograph with realistic, natural skin tones, authentic clothing colors, and soft daylight illumination. Preserve the exact composition, facial details, textures, and lighting contrast without adding modern artifacts.",
    denoiseStrength: 0.6,
  },
  {
    id: "remove_watermark",
    titleKey: "studio.retouch.watermarkTitle",
    descKey: "studio.retouch.watermarkDesc",
    prompt:
      "Remove all semi-transparent text overlays, repeated logos, and watermarks cleanly across the entire image, reconstructing the underlying background texture, lighting, and fine details seamlessly while keeping the main subject unchanged.",
    denoiseStrength: 0.6,
  },
];

/**
 * Builds an instruction-edit prompt for seamless masked text replacement.
 * Pure helper kept under unit tests to guarantee crisp, predictable instructions.
 */
export function buildSeamlessTextReplacePrompt(
  newText: string,
  preserveStyle: boolean,
): string {
  const cleaned = newText.trim();
  if (!cleaned) return "";
  if (preserveStyle) {
    return `Replace the text inside the masked region with exact text "${cleaned}". Strictly match the original font family, stroke weight, perspective, color, shadow, lighting, and surrounding background texture seamlessly.`;
  }
  return `Replace the text inside the masked region cleanly with exact text "${cleaned}", blending naturally into the surrounding background.`;
}
