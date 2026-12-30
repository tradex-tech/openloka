import type { RagCitation } from "@/core/types/ipc";
import { useProjectRagStore } from "@/features/chat/rag/useProjectRagStore";
import { useChatStore } from "@/features/chat/useChatStore";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";

export function applyChatRagPreview(state: string): boolean {
  if (state !== "rag" && state !== "rag_drawer" && state !== "rag_modal") {
    return false;
  }

  const projectId = "preview-proj-enterprise";
  const convId = "preview-conv-rag";
  const citations: RagCitation[] = [
    {
      citationIndex: 1,
      sourceId: "local",
      sourceLabel: null,
      parentBlockId: "par-contract-7-3",
      documentId: "doc-contract-2026",
      fileName: "2026_Enterprise_MSA_v4.pdf",
      docKind: "pdf",
      sectionPath: "第 7 章 違約責任與賠償 > 7.3 重大過失與資安外洩例外",
      locatorLabel: "p.14",
      rerankScore: 0.994,
      excerpt: "因重大過失或機密外洩所致損害，賠償責任上限提高為年度合約總價金之 300%。",
      parentContent:
        "### 7.3 重大過失與資安外洩例外條款\n\n除第 7.2 條一般賠償上限（年度合約總價金 20%）之規定外，若任一方因故意、重大過失，或違反第 9 章企業機密資料保護義務導致客戶資料外洩，因重大過失或機密外洩所致損害，賠償責任上限提高為年度合約總價金之 300%，且不受間接損害免責之限制。",
    },
    {
      citationIndex: 2,
      sourceId: "local",
      sourceLabel: null,
      parentBlockId: "par-q4-sheet",
      documentId: "doc-fin-q4",
      fileName: "Q4_Financial_Audit_2026.xlsx",
      docKind: "excel",
      sectionPath: "Sheet: APAC_Summary",
      locatorLabel: "Sheet: APAC_Summary (rows 1-4)",
      rerankScore: 0.972,
      excerpt: "| APAC Enterprise | $4,820,000 | 68.4% | +24.1% YoY |",
      parentContent:
        "| Region Segment | Annual Contract Value | Gross Margin | YoY Growth |\n| --- | --- | --- | --- |\n| North America | $6,150,000 | 64.2% | +18.5% YoY |\n| APAC Enterprise | $4,820,000 | 68.4% | +24.1% YoY |\n| EMEA Enterprise | $3,490,000 | 62.9% | +15.0% YoY |",
    },
    {
      citationIndex: 3,
      sourceId: "local",
      sourceLabel: null,
      parentBlockId: "par-uma-rs",
      documentId: "doc-planner-rs",
      fileName: "placement.rs",
      docKind: "code",
      sectionPath: "fn compute_uma_moe_placement",
      locatorLabel: "L42-L68",
      rerankScore: 0.918,
      excerpt: "load_mode: Some(\"none\".to_string()), moe_cache_fit: true",
      parentContent:
        "```rust\npub fn compute_uma_moe_placement(fits_wddm_budget: bool) -> UmaPlacement {\n    UmaPlacement {\n        gpu_layers: 999,\n        cpu_moe_all: false,\n        moe_cache_fit: true,\n        load_mode: fits_wddm_budget.then(|| \"none\".to_string()),\n    }\n}\n```",
    },
  ];

  useRuntimeStore.setState({
    status: {
      state: "running",
      activeModelId: "preview-gemma4-26b",
      activeModelName: "Gemma-4-26B-A4B-It (UD-IQ4_XS)",
      activeEngineId: "llama-vulkan-b13733",
      activeProfile: null,
      plan: null,
      lastError: null,
      idleSecondsRemaining: null,
      supportsVision: false,
    },
  });

  useChatStore.setState({
    projects: [
      {
        id: projectId,
        name: "2026 企業法務與財報稽核",
        systemPrompt: "回答請務必引用專案知識庫依據並標註來源代號。",
        createdAt: Date.now() - 86400000,
        updatedAt: Date.now() - 3600000,
      },
    ],
    conversations: [
      {
        id: convId,
        projectId,
        title: "重大過失賠償上限與 APAC Q4 毛利率核對",
        modelId: "preview-gemma4-26b",
        systemPrompt: null,
        createdAt: Date.now() - 1800000,
        updatedAt: Date.now() - 60000,
      },
    ],
    activeConversationId: convId,
    messages: [
      {
        id: "rag-msg-u1",
        conversationId: convId,
        role: "user",
        content:
          "請核對 2026 主合約中「重大過失或資安外洩」的賠償上限比例，並列出 APAC 企業部門 Q4 年度合約總額與毛利率。",
        thinkingContent: null,
        modelId: "preview-gemma4-26b",
        metrics: null,
        attachments: [],
        citations: [],
        createdAt: Date.now() - 12000,
      },
      {
        id: "rag-msg-a1",
        conversationId: convId,
        role: "assistant",
        content:
          "根據專案知識庫查證結果：\n\n1. **重大過失與資安外洩賠償上限**：雖然一般違約賠償上限為年度合約總價金之 20%，但若因重大過失或違反機密保護義務導致資料外洩，賠償上限提高至**年度合約總價金之 300%** [S1]。\n2. **APAC 企業部門 Q4 財務表現**：年度合約總額（ACV）為 **$4,820,000**，毛利率達 **68.4%**（年增率 +24.1% YoY）[S2]。\n3. **本機推理資源隔離**：檢索與精排全程運行於 CPU P-Core，主 GPU 模型採 `--load-mode none` 與 `--moe-cache-fit` 零驅逐常駐 [S3]。",
        thinkingContent: null,
        modelId: "preview-gemma4-26b",
        metrics: {
          ttftMs: 495,
          durationMs: 4820,
          promptTokens: 1140,
          completionTokens: 138,
          promptTokensPerSec: 278.4,
          tokensPerSec: 14.2,
          peakVramMb: 14680,
          peakRamMb: 18920,
        },
        attachments: [],
        citations,
        createdAt: Date.now() - 5000,
      },
    ],
    streamingRequestId: null,
    streamingContent: "",
    streamingThinking: "",
    streamingToolEvents: [],
  });

  useProjectRagStore.setState({
    engineStatus: {
      installed: true,
      embeddingModelName: "IBM Granite-Embedding-97M-Multilingual-R2 (INT8)",
      rerankerModelName: "mMARCO-mMiniLMv2-L12-H384 (INT8)",
      embeddingDim: 384,
      license: "Apache-2.0",
      deviceLane: "AuxCpuPcore",
      totalSizeBytes: 258_862_446,
    },
    drawerOpen: state === "rag_drawer",
    activePreviewCitation: state === "rag_modal" ? citations[1] : null,
    summariesByProject: {
      [projectId]: {
        projectId,
        documentCount: 3,
        readyDocumentCount: 3,
        parentBlockCount: 28,
        childChunkCount: 94,
        totalEstimatedTokens: 21_480,
        strictGrounding: true,
        recommendedTier: "hybrid_rerank",
        engineInstalled: true,
      },
    },
    documentsByProject: {
      [projectId]: [
        {
          id: "doc-contract-2026",
          projectId,
          fileName: "2026_Enterprise_MSA_v4.pdf",
          sourcePath: "C:\\Docs\\Legal\\2026_Enterprise_MSA_v4.pdf",
          docKind: "pdf",
          fileSizeBytes: 2_480_120,
          mtimeMs: Date.now() - 7200000,
          sha256: "704c1ebca5fbb7cd",
          status: "ready",
          errorMessage: null,
          parentCount: 16,
          childCount: 58,
          estimatedTokens: 14_200,
          ocrPages: 3,
          createdAt: Date.now() - 7200000,
          updatedAt: Date.now() - 7200000,
        },
        {
          id: "doc-fin-q4",
          projectId,
          fileName: "Q4_Financial_Audit_2026.xlsx",
          sourcePath: "C:\\Docs\\Finance\\Q4_Financial_Audit_2026.xlsx",
          docKind: "excel",
          fileSizeBytes: 418_560,
          mtimeMs: Date.now() - 5400000,
          sha256: "6c2513767fb63d00",
          status: "ready",
          errorMessage: null,
          parentCount: 7,
          childCount: 22,
          estimatedTokens: 4_650,
          ocrPages: 0,
          createdAt: Date.now() - 5400000,
          updatedAt: Date.now() - 5400000,
        },
        {
          id: "doc-planner-rs",
          projectId,
          fileName: "placement.rs",
          sourcePath: "C:\\Repo\\openloka\\placement.rs",
          docKind: "code",
          fileSizeBytes: 12_840,
          mtimeMs: Date.now() - 3600000,
          sha256: "51947676cae1f991",
          status: "ready",
          errorMessage: null,
          parentCount: 5,
          childCount: 14,
          estimatedTokens: 2_630,
          ocrPages: 0,
          createdAt: Date.now() - 3600000,
          updatedAt: Date.now() - 3600000,
        },
      ],
    },
  });

  return true;
}
