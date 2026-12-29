import { describe, expect, it } from "vitest";
import { buildSeamlessTextReplacePrompt, RETOUCH_PRESETS } from "./retouchPresets";

describe("retouchPresets", () => {
  it("builds seamless text replacement prompt with and without style preservation", () => {
    expect(buildSeamlessTextReplacePrompt("   ", true)).toBe("");

    const styled = buildSeamlessTextReplacePrompt("  OpenLoka Pro  ", true);
    expect(styled).toContain('"OpenLoka Pro"');
    expect(styled).toContain("font family");
    expect(styled).toContain("perspective");

    const plain = buildSeamlessTextReplacePrompt("Hello", false);
    expect(plain).toContain('"Hello"');
    expect(plain).not.toContain("font family");
  });

  it("exposes three curated presets with safe denoise ranges", () => {
    expect(RETOUCH_PRESETS.map((p) => p.id)).toEqual([
      "old_photo_restore",
      "colorize_bw",
      "remove_watermark",
    ]);
    for (const preset of RETOUCH_PRESETS) {
      expect(preset.prompt.length).toBeGreaterThan(40);
      expect(preset.denoiseStrength).toBeGreaterThan(0);
      expect(preset.denoiseStrength).toBeLessThanOrEqual(1);
    }
  });
});
