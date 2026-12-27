import { tauriClient } from "@/core/ipc/tauriClient";
import { fileToBase64DataUrl, isTauriRuntime } from "../studioUtils";
import { toAppError, type StudioLibrarySlice, type StudioSliceCreator } from "./types";

export const createLibrarySlice: StudioSliceCreator<StudioLibrarySlice> = (set, get) => ({
  viewMode: "canvas",
  libraryScope: "all",
  libraryMediaFilter: null,
  libraryQuery: "",
  libraryTagFilter: null,

  collections: [],
  sessions: [],
  activeSessionId: null,
  allAssetsCount: 0,
  inboxCount: 0,
  favoritesCount: 0,
  assets: [],
  loading: false,
  inspectedAsset: null,
  inspectedLineage: [],

  refreshCollections: async () => {
    if (!isTauriRuntime()) return;
    const cols = await tauriClient.studioListCollections();
    set({ collections: cols });
  },

  refreshSessions: async () => {
    if (!isTauriRuntime()) return;
    const sessions = await tauriClient.studioListSessions();
    set({ sessions });
  },

  refreshCounts: async () => {
    if (!isTauriRuntime()) return;
    const all = await tauriClient.studioListAssets();
    const inbox = all.filter((a) => a.collectionId === null).length;
    const favs = all.filter((a) => a.isFavorite).length;
    set({ allAssetsCount: all.length, inboxCount: inbox, favoritesCount: favs });
  },

  refreshAssets: async () => {
    if (!isTauriRuntime()) return;
    const { libraryScope, libraryMediaFilter, libraryQuery, libraryTagFilter } = get();
    const params =
      libraryScope === "all"
        ? {}
        : libraryScope === "inbox"
          ? { inboxOnly: true }
          : libraryScope === "favorites"
            ? { favoriteOnly: true }
            : { collectionId: libraryScope };
    const assets = await tauriClient.studioListAssets({
      ...params,
      mediaType: libraryMediaFilter,
      query: libraryQuery.trim() || undefined,
      tag: libraryTagFilter,
    });
    set({ assets });
  },

  openSession: async (sessionId) => {
    if (!isTauriRuntime()) return;
    try {
      const list = await tauriClient.studioListSessionAssets(sessionId);
      const latest = list.length > 0 ? list[list.length - 1] : null;
      set({
        viewMode: "canvas",
        activeSessionId: sessionId,
        sessionAssets: list,
        activeAsset: latest,
        compareBeforeAsset: null,
        compareEnabled: false,
        pendingEditDecision: false,
        activeTool: "none",
        pendingMaskBase64: null,
        savedPromptBeforeAnnotate: null,
        lastUsedMaskBase64: null,
        lastMaskPrompt: "",
        lastEditWasMasked: false,
        prompt: latest?.prompt ?? "",
        lastError: null,
      });
      if (latest) {
        void tauriClient
          .studioGetLineage(latest.rootAssetId)
          .then((lin) => set({ lineage: lin }))
          .catch(() => set({ lineage: [latest] }));
      } else {
        set({ lineage: [] });
      }
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  deleteSession: async (sessionId) => {
    try {
      await tauriClient.studioDeleteSession(sessionId);
      if (get().activeSessionId === sessionId) {
        get().newCanvas();
      }
      await get().refreshSessions();
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  setViewMode: (mode) => set({ viewMode: mode }),

  openLibraryScope: async (scope) => {
    set({ libraryScope: scope, viewMode: "library", libraryTagFilter: null });
    await get().refreshAssets();
  },

  setLibraryMediaFilter: async (media) => {
    set({ libraryMediaFilter: media });
    await get().refreshAssets();
  },

  setLibraryQuery: (query) => {
    set({ libraryQuery: query });
    void get().refreshAssets();
  },

  setLibraryTagFilter: async (tag) => {
    set({ libraryTagFilter: tag });
    await get().refreshAssets();
  },

  openDetailDrawer: async (asset) => {
    set({ inspectedAsset: asset, inspectedLineage: [asset] });
    if (!isTauriRuntime()) return;
    try {
      const lin = await tauriClient.studioGetLineage(asset.rootAssetId);
      set({ inspectedLineage: lin });
    } catch {
      // Keep single asset fallback.
    }
  },

  closeDetailDrawer: () => set({ inspectedAsset: null, inspectedLineage: [] }),

  createCollection: async (name) => {
    try {
      const created = await tauriClient.studioCreateCollection(name);
      await get().refreshCollections();
      return created;
    } catch (err) {
      set({ lastError: toAppError(err) });
      return null;
    }
  },

  renameCollection: async (id, name) => {
    try {
      await tauriClient.studioRenameCollection(id, name);
      await Promise.all([get().refreshCollections(), get().refreshAssets()]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  deleteCollection: async (id) => {
    try {
      await tauriClient.studioDeleteCollection(id, true);
      if (get().libraryScope === id) {
        set({ libraryScope: "all" });
      }
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  importFromFile: async (file) => {
    try {
      const { dataUrl, mimeType } = await fileToBase64DataUrl(file);
      const colId =
        get().viewMode === "library" &&
        !["all", "inbox", "favorites"].includes(get().libraryScope)
          ? get().libraryScope
          : null;
      const asset = await tauriClient.studioImportImageBytes({
        bytesBase64: dataUrl,
        mimeType,
        collectionId: colId,
      });
      set({
        activeSessionId: asset.sessionId ?? null,
        sessionAssets: [asset],
      });
      await get().openAssetInCanvas(asset);
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
      return asset;
    } catch (err) {
      set({ lastError: toAppError(err) });
      return null;
    }
  },

  importFromPath: async (sourcePath) => {
    try {
      const colId =
        get().viewMode === "library" &&
        !["all", "inbox", "favorites"].includes(get().libraryScope)
          ? get().libraryScope
          : null;
      const asset = await tauriClient.studioImportImage(sourcePath, colId);
      set({
        activeSessionId: asset.sessionId ?? null,
        sessionAssets: [asset],
      });
      await get().openAssetInCanvas(asset);
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
      return asset;
    } catch (err) {
      set({ lastError: toAppError(err) });
      return null;
    }
  },

  moveAsset: async (assetId, collectionId) => {
    try {
      const updated = await tauriClient.studioMoveAsset(assetId, collectionId);
      set((s) => ({
        activeAsset: s.activeAsset?.id === assetId ? updated : s.activeAsset,
        inspectedAsset: s.inspectedAsset?.id === assetId ? updated : s.inspectedAsset,
        lineage: s.lineage.map((a) => (a.id === assetId ? updated : a)),
      }));
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  toggleFavorite: async (assetId) => {
    const target =
      get().assets.find((a) => a.id === assetId) ??
      (get().activeAsset?.id === assetId ? get().activeAsset : null) ??
      (get().inspectedAsset?.id === assetId ? get().inspectedAsset : null);
    if (!target) return;
    try {
      const updated = await tauriClient.studioUpdateAssetMeta({
        assetId,
        isFavorite: !target.isFavorite,
      });
      set((s) => ({
        activeAsset: s.activeAsset?.id === assetId ? updated : s.activeAsset,
        inspectedAsset: s.inspectedAsset?.id === assetId ? updated : s.inspectedAsset,
        assets: s.assets.map((a) => (a.id === assetId ? updated : a)),
      }));
      await get().refreshCounts();
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  updateTags: async (assetId, tags) => {
    try {
      const updated = await tauriClient.studioUpdateAssetMeta({ assetId, tags });
      set((s) => ({
        activeAsset: s.activeAsset?.id === assetId ? updated : s.activeAsset,
        inspectedAsset: s.inspectedAsset?.id === assetId ? updated : s.inspectedAsset,
        assets: s.assets.map((a) => (a.id === assetId ? updated : a)),
      }));
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  deleteAsset: async (assetId, deleteFile = true) => {
    try {
      await tauriClient.studioDeleteAsset(assetId, deleteFile);
      const prev = get();
      const nextSession = prev.sessionAssets.filter((a) => a.id !== assetId);
      const nextLineage = prev.lineage.filter((a) => a.id !== assetId);
      if (prev.activeAsset?.id === assetId) {
        const fallback =
          nextLineage.length > 0
            ? nextLineage[nextLineage.length - 1]
            : nextSession.length > 0
              ? nextSession[nextSession.length - 1]
              : null;
        set({
          activeAsset: fallback,
          activeSessionId: fallback ? prev.activeSessionId : null,
          sessionAssets: nextSession,
          lineage:
            fallback && nextLineage.some((a) => a.id === fallback.id)
              ? nextLineage
              : fallback
                ? [fallback]
                : [],
          compareBeforeAsset: null,
          compareEnabled: false,
          activeTool: "none",
          pendingMaskBase64: null,
          promptMode: fallback ? prev.promptMode : "generate",
        });
      } else {
        set({
          sessionAssets: nextSession,
          lineage: nextLineage,
        });
      }
      if (prev.inspectedAsset?.id === assetId) {
        set({ inspectedAsset: null, inspectedLineage: [] });
      }
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  revealInExplorer: async (params) => {
    try {
      await tauriClient.studioRevealInExplorer(params);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  exportAsset: async (assetId, targetPath, format, quality) => {
    try {
      await tauriClient.studioExportAsset({ assetId, targetPath, format, quality });
      set({ noticeKey: "studio.exported" });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },
});
