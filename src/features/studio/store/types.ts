import type { StateCreator } from "zustand";
import { isAppErrorPayload } from "@/core/ipc/tauriClient";
import type {
  AppErrorPayload,
  FaceRestoreRequest,
  IdPhotoRequest,
  OcrResult,
  OutpaintSpec,
  QuickEditOps,
  StudioAcceleratorPack,
  StudioAsset,
  StudioCollection,
  StudioMediaType,
  StudioModelRecord,
  StudioPromptMode,
  StudioQualityPreset,
  StudioSession,
  UpscalePreset,
} from "@/core/types/ipc";
import type { StudioAspectRatio } from "../studioUtils";

export type StudioViewMode = "canvas" | "library";
export type StudioActiveTool =
  | "none"
  | "annotate"
  | "outpaint"
  | "cutout"
  | "upscale"
  | "ocr"
  | "retouch"
  | "quick_edit";
export type StudioPromptSubmitMode = "generate" | "edit";

export interface ActiveStudioJob {
  jobId: string;
  batchId?: string;
  phase: string;
  percent: number;
  currentStep: number;
  totalSteps: number;
  itemIndex?: number;
  itemTotal?: number;
  startedAtMs?: number;
  modelLabel?: string;
  promptPreview?: string;
  width?: number;
  height?: number;
}

export interface StudioModelPresetOption {
  family: string;
  label: string;
  steps: number;
  cfg: number;
  sampler: string;
  supportsNegative: boolean;
}

export interface StudioLibrarySlice {
  viewMode: StudioViewMode;
  libraryScope: string; // "all" | "inbox" | "favorites" | collectionId
  libraryMediaFilter: StudioMediaType | null;
  libraryQuery: string;
  libraryTagFilter: string | null;

  collections: StudioCollection[];
  sessions: StudioSession[];
  activeSessionId: string | null;
  allAssetsCount: number;
  inboxCount: number;
  favoritesCount: number;
  assets: StudioAsset[];
  loading: boolean;
  inspectedAsset: StudioAsset | null;
  inspectedLineage: StudioAsset[];

  refreshCollections: () => Promise<void>;
  refreshSessions: () => Promise<void>;
  refreshAssets: () => Promise<void>;
  refreshCounts: () => Promise<void>;
  openSession: (sessionId: string) => Promise<void>;
  deleteSession: (sessionId: string) => Promise<void>;

  setViewMode: (mode: StudioViewMode) => void;
  openLibraryScope: (scope: string) => Promise<void>;
  setLibraryMediaFilter: (media: StudioMediaType | null) => Promise<void>;
  setLibraryQuery: (query: string) => void;
  setLibraryTagFilter: (tag: string | null) => Promise<void>;
  openDetailDrawer: (asset: StudioAsset) => Promise<void>;
  closeDetailDrawer: () => void;

  createCollection: (name: string) => Promise<StudioCollection | null>;
  renameCollection: (id: string, name: string) => Promise<void>;
  deleteCollection: (id: string) => Promise<void>;

  importFromFile: (file: File) => Promise<StudioAsset | null>;
  importFromPath: (sourcePath: string) => Promise<StudioAsset | null>;
  moveAsset: (assetId: string, collectionId: string | null) => Promise<void>;
  toggleFavorite: (assetId: string) => Promise<void>;
  updateTags: (assetId: string, tags: string[]) => Promise<void>;
  deleteAsset: (assetId: string, deleteFile?: boolean) => Promise<void>;
  revealInExplorer: (params: { assetId?: string; collectionId?: string }) => Promise<void>;
  exportAsset: (
    assetId: string,
    targetPath: string,
    format?: "png" | "jpg" | "webp",
    quality?: number,
  ) => Promise<void>;
}

export interface StudioParamsSlice {
  installedModels: StudioModelRecord[];
  acceleratorPacks: StudioAcceleratorPack[];
  useAcceleratorLora: boolean;
  installingAcceleratorPackId: string | null;
  enhancingPrompt: boolean;
  prompt: string;
  negativePrompt: string;
  aspectRatio: StudioAspectRatio;
  qualityPreset: StudioQualityPreset;
  batchCount: 1 | 2 | 4;
  selectedModelFamily: string;
  width: number;
  height: number;
  lockAspect: boolean;
  steps: number;
  cfgScale: number;
  sampler: string;
  seed: number | null;
  seedLocked: boolean;
  denoiseStrength: number;
  inpaintDenoiseStrength: number;
  featherPx: number;
  referenceAsset: StudioAsset | null;

  refreshModels: () => Promise<void>;
  refreshAcceleratorPacks: () => Promise<void>;
  setUseAcceleratorLora: (enabled: boolean) => void;
  installAcceleratorPack: (packId: string) => Promise<void>;
  removeAcceleratorPack: (packId: string) => Promise<void>;
  setPrompt: (v: string) => void;
  setNegativePrompt: (v: string) => void;
  setAspectRatio: (ratio: StudioAspectRatio) => void;
  setQualityPreset: (preset: StudioQualityPreset) => void;
  setBatchCount: (count: 1 | 2 | 4) => void;
  selectModelFamily: (family: string) => void;
  resetModelDefaults: () => void;
  setDimensions: (width: number, height: number) => void;
  setLockAspect: (lock: boolean) => void;
  setSteps: (steps: number) => void;
  setCfgScale: (cfg: number) => void;
  setSampler: (sampler: string) => void;
  setSeed: (seed: number | null) => void;
  setSeedLocked: (locked: boolean) => void;
  setDenoiseStrength: (v: number) => void;
  setInpaintDenoiseStrength: (v: number) => void;
  setFeatherPx: (px: number) => void;
  setReferenceAsset: (asset: StudioAsset | null) => void;
  applyRemix: (asset: StudioAsset) => void;
  attachReferenceFromPath: (sourcePath: string) => Promise<void>;
  enhancePrompt: (mode: StudioPromptMode) => Promise<void>;
}

export interface StudioWorkspaceSlice {
  activeAsset: StudioAsset | null;
  sessionAssets: StudioAsset[];
  compareBeforeAsset: StudioAsset | null;
  compareEnabled: boolean;
  pendingEditDecision: boolean;
  jobPreviewDataUrl: string | null;
  lineage: StudioAsset[];

  activeTool: StudioActiveTool;
  promptMode: StudioPromptSubmitMode;
  pendingMaskBase64: string | null;
  pendingOutpaint: OutpaintSpec | null;
  savedPromptBeforeAnnotate: string | null;
  lastUsedMaskBase64: string | null;
  lastMaskPrompt: string;
  lastEditWasMasked: boolean;
  cutoutBg: string;
  batchModalOpen: boolean;

  ocrResult: OcrResult | null;
  ocrAssetId: string | null;
  ocrLoading: boolean;
  ocrHighlightIndex: number | null;
  onOpenImageModelsCallback: (() => void) | null;

  activeJob: ActiveStudioJob | null;
  lastError: AppErrorPayload | null;
  noticeKey: string | null;

  hydrate: () => Promise<void>;
  initListeners: () => Promise<() => void>;
  acceptEditDecision: () => void;
  revertEditDecision: () => Promise<void>;
  retryEditWithMask: () => Promise<void>;
  exitAnnotate: () => void;

  newCanvas: () => void;
  backToCanvas: () => void;
  openAssetInCanvas: (asset: StudioAsset) => Promise<void>;
  selectSessionAsset: (asset: StudioAsset) => Promise<void>;
  selectLineageVersion: (asset: StudioAsset) => void;
  setCompareEnabled: (enabled: boolean) => void;
  setActiveTool: (tool: StudioActiveTool) => void;
  setPromptMode: (mode: StudioPromptSubmitMode) => void;
  setPendingMaskBase64: (mask: string | null) => void;
  setPendingOutpaint: (spec: OutpaintSpec | null) => void;
  setCutoutBg: (bg: string) => void;
  setBatchModalOpen: (open: boolean) => void;
  clearError: () => void;
  showNotice: (key: string | null) => void;

  runQuickEdit: (ops: QuickEditOps) => Promise<StudioAsset | null>;
  runRemoveBackground: () => Promise<void>;
  runGenerateIdPhoto: (request: IdPhotoRequest) => Promise<void>;
  runExportIdPhotoSheet: (request: IdPhotoRequest) => Promise<void>;
  runEraseObject: (maskBase64: string) => Promise<void>;
  runUpscale: (scale: 2 | 4, preset: UpscalePreset) => Promise<void>;
  runFaceRestore: (request: FaceRestoreRequest) => Promise<void>;
  runOcr: () => Promise<void>;
  clearOcr: () => void;
  setOcrHighlightIndex: (idx: number | null) => void;
  setOnOpenImageModelsCallback: (cb: (() => void) | null) => void;
  runRetouchPreset: (prompt: string, denoiseStrength: number) => Promise<void>;
  generateImage: () => Promise<void>;
  generateVideo: (params: {
    modelId: string;
    sourceAssetId?: string | null;
    width: number;
    height: number;
    frames: number;
    fps: number;
    interpolateFactor?: 1 | 2 | 3;
  }) => Promise<void>;
  extractVideoFrame: (videoAssetId: string, pngDataUrl: string, timestampMs: number) => Promise<void>;
  runEditImage: (opts?: {
    maskBase64?: string | null;
    outpaint?: OutpaintSpec | null;
    promptOverride?: string;
    denoiseOverride?: number;
  }) => Promise<void>;
  startBatch: (params: {
    paths: string[];
    tool: "bg_remove" | "upscale";
    outputDir: string;
    scale?: 2 | 4;
    preset?: UpscalePreset;
  }) => Promise<void>;
  cancelActiveJob: () => Promise<void>;
}

export type StudioState = StudioLibrarySlice & StudioParamsSlice & StudioWorkspaceSlice;

export type StudioSliceCreator<T> = StateCreator<StudioState, [], [], T>;

export function toAppError(err: unknown): AppErrorPayload {
  if (isAppErrorPayload(err)) return err;
  return {
    code: "ERR_INTERNAL",
    message: err instanceof Error ? err.message : String(err),
    detail: null,
  };
}
