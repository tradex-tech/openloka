import type { ReactElement } from "react";
import type { StudioAsset } from "@/core/types/ipc";
import { getStudioModelCapability } from "@/features/models/studioCapability";
import { CutoutIdPhotoSidePanel } from "./CutoutIdPhotoSidePanel";
import { OcrSidePanel } from "./OcrSidePanel";
import { QuickEditPopover } from "./QuickEditPopover";
import { RetouchPresetsSidePanel } from "./RetouchPresetsSidePanel";
import { UpscaleSidePanel } from "./UpscaleSidePanel";
import { useStudioStore, type StudioActiveTool } from "./useStudioStore";

export interface StudioSidePanelContext {
  asset: StudioAsset;
  busy: boolean;
  close: () => void;
}

type SidePanelRenderer = (ctx: StudioSidePanelContext) => ReactElement;

/**
 * Declarative registry mapping side-panel tool IDs to their docked 228px Bento panels.
 * Adding a new v0.2.4 tool (OCR, Face Restore, etc.) only requires registering its entry here
 * and in `studioToolRegistry.ts` — zero edits to `StudioCanvas.tsx` or `StudioPage.tsx`.
 */
const SIDE_PANEL_REGISTRY: Partial<Record<StudioActiveTool, SidePanelRenderer>> = {
  cutout: ({ asset, busy, close }) => {
    const cutoutBg = useStudioStore.getState().cutoutBg;
    const setCutoutBg = useStudioStore.getState().setCutoutBg;
    const runRemoveBackground = useStudioStore.getState().runRemoveBackground;
    const runGenerateIdPhoto = useStudioStore.getState().runGenerateIdPhoto;
    const runExportIdPhotoSheet = useStudioStore.getState().runExportIdPhotoSheet;
    return (
      <CutoutIdPhotoSidePanel
        asset={asset}
        busy={busy}
        cutoutBg={cutoutBg}
        onChangeCutoutBg={setCutoutBg}
        onRemoveBackground={() => void runRemoveBackground()}
        onGenerateIdPhoto={(req) => void runGenerateIdPhoto(req)}
        onExportIdPhotoSheet={(req) => void runExportIdPhotoSheet(req)}
        onClose={close}
      />
    );
  },
  upscale: ({ asset, busy, close }) => {
    const runUpscale = useStudioStore.getState().runUpscale;
    const runFaceRestore = useStudioStore.getState().runFaceRestore;
    return (
      <UpscaleSidePanel
        asset={asset}
        busy={busy}
        onApply={(scale, preset) => {
          close();
          void runUpscale(scale, preset);
        }}
        onRestoreFaces={(req) => {
          close();
          void runFaceRestore(req);
        }}
        onClose={close}
      />
    );
  },
  ocr: ({ asset, close }) => {
    const state = useStudioStore.getState();
    const matchesAsset = state.ocrAssetId === asset.id;
    return (
      <OcrSidePanel
        result={matchesAsset ? state.ocrResult : null}
        loading={state.ocrLoading}
        highlightIndex={matchesAsset ? state.ocrHighlightIndex : null}
        onRunOcr={() => void state.runOcr()}
        onHighlightChange={state.setOcrHighlightIndex}
        onClose={close}
      />
    );
  },
  retouch: ({ busy, close }) => {
    const state = useStudioStore.getState();
    const hasEditModel = state.installedModels.some((m) => {
      if (m.role !== "t2i" && m.role !== "edit" && m.role !== "inpaint") return false;
      const cap = getStudioModelCapability(m.family, m.role);
      return cap === "edit" || cap === "hybrid";
    });
    return (
      <RetouchPresetsSidePanel
        busy={busy}
        hasEditModel={hasEditModel}
        onApplyPreset={(preset) => void state.runRetouchPreset(preset.prompt, preset.denoiseStrength)}
        onOpenImageModels={() => state.onOpenImageModelsCallback?.()}
        onClose={close}
      />
    );
  },
  quick_edit: ({ asset, close }) => {
    const runQuickEdit = useStudioStore.getState().runQuickEdit;
    return (
      <QuickEditPopover
        asset={asset}
        onApply={async (ops) => {
          await runQuickEdit(ops);
        }}
        onClose={close}
      />
    );
  },
};

interface StudioToolPanelHostProps {
  activeTool: StudioActiveTool;
  asset: StudioAsset;
}

export function StudioToolPanelHost({ activeTool, asset }: StudioToolPanelHostProps) {
  const busy = useStudioStore((s) => s.activeJob !== null);
  const setActiveTool = useStudioStore((s) => s.setActiveTool);
  // Subscribe to OCR & installed-model slices so docked panels re-render reactively.
  useStudioStore((s) => s.ocrResult);
  useStudioStore((s) => s.ocrAssetId);
  useStudioStore((s) => s.ocrLoading);
  useStudioStore((s) => s.ocrHighlightIndex);
  useStudioStore((s) => s.installedModels);
  const renderer = SIDE_PANEL_REGISTRY[activeTool];
  if (!renderer) return null;
  return renderer({
    asset,
    busy,
    close: () => setActiveTool("none"),
  });
}
