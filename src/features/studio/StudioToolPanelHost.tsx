import type { ReactElement } from "react";
import type { StudioAsset } from "@/core/types/ipc";
import { CutoutIdPhotoSidePanel } from "./CutoutIdPhotoSidePanel";
import { QuickEditPopover } from "./QuickEditPopover";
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
    return (
      <UpscaleSidePanel
        asset={asset}
        busy={busy}
        onApply={(scale, preset) => {
          close();
          void runUpscale(scale, preset);
        }}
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
  const renderer = SIDE_PANEL_REGISTRY[activeTool];
  if (!renderer) return null;
  return renderer({
    asset,
    busy,
    close: () => setActiveTool("none"),
  });
}
