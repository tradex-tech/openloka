import type {
  BenchmarkResult,
  ChatImageAttachment,
  Conversation,
  LaunchPlan,
  MessageRecord,
  ModelProfile,
  PlanOverrides,
  Project,
  RuntimeStatus,
  SamplingOverrides,
} from "@/core/types/ipc";
import { callIpc } from "./invoke";

export const chatClient = {
  // Runtime
  computeLaunchPlan(modelId: string, overrides?: PlanOverrides): Promise<LaunchPlan> {
    return callIpc<LaunchPlan>("compute_launch_plan", {
      modelId,
      overrides: overrides ?? null,
    });
  },
  startModel(modelId: string, overrides?: PlanOverrides): Promise<RuntimeStatus> {
    return callIpc<RuntimeStatus>("start_model", {
      modelId,
      overrides: overrides ?? null,
    });
  },
  stopModel(): Promise<RuntimeStatus> {
    return callIpc<RuntimeStatus>("stop_model");
  },
  getRuntimeStatus(): Promise<RuntimeStatus> {
    return callIpc<RuntimeStatus>("get_runtime_status");
  },
  getEngineLogs(): Promise<string[]> {
    return callIpc<string[]>("get_engine_logs");
  },
  runQuickBenchmark(): Promise<BenchmarkResult> {
    return callIpc<BenchmarkResult>("run_quick_benchmark");
  },

  // Projects & Conversations
  listProjects(): Promise<Project[]> {
    return callIpc<Project[]>("list_projects");
  },
  createProject(name: string, systemPrompt?: string): Promise<Project> {
    return callIpc<Project>("create_project", {
      name,
      systemPrompt: systemPrompt ?? null,
    });
  },
  updateProject(params: {
    projectId: string;
    name?: string | null;
    systemPrompt?: string | null;
  }): Promise<Project> {
    return callIpc<Project>("update_project", {
      projectId: params.projectId,
      name: params.name ?? null,
      systemPrompt: params.systemPrompt ?? null,
    });
  },
  deleteProject(projectId: string): Promise<void> {
    return callIpc<void>("delete_project", { projectId });
  },
  moveConversationToProject(
    conversationId: string,
    projectId: string | null,
  ): Promise<Conversation> {
    return callIpc<Conversation>("move_conversation_to_project", {
      conversationId,
      projectId,
    });
  },
  listConversations(): Promise<Conversation[]> {
    return callIpc<Conversation[]>("list_conversations");
  },
  createConversation(
    title?: string,
    modelId?: string,
    systemPrompt?: string,
    projectId?: string,
  ): Promise<Conversation> {
    return callIpc<Conversation>("create_conversation", {
      title: title ?? null,
      modelId: modelId ?? null,
      systemPrompt: systemPrompt ?? null,
      projectId: projectId ?? null,
    });
  },
  updateConversation(params: {
    conversationId: string;
    title?: string | null;
    systemPrompt?: string | null;
  }): Promise<Conversation> {
    return callIpc<Conversation>("update_conversation", {
      conversationId: params.conversationId,
      title: params.title ?? null,
      systemPrompt: params.systemPrompt ?? null,
    });
  },
  getMessages(conversationId: string): Promise<MessageRecord[]> {
    return callIpc<MessageRecord[]>("get_messages", { conversationId });
  },
  deleteConversation(conversationId: string): Promise<void> {
    return callIpc<void>("delete_conversation", { conversationId });
  },
  deleteMessage(messageId: string): Promise<void> {
    return callIpc<void>("delete_message", { messageId });
  },
  sendChatMessage(
    conversationId: string,
    content: string,
    samplingOverrides?: SamplingOverrides,
    images?: ChatImageAttachment[],
  ): Promise<string> {
    return callIpc<string>("send_chat_message", {
      conversationId,
      content,
      samplingOverrides: samplingOverrides ?? null,
      images: images && images.length > 0 ? images : null,
    });
  },
  prewarmChatImages(images: ChatImageAttachment[]): Promise<boolean> {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      return Promise.resolve(false);
    }
    return callIpc<boolean>("chat_prewarm_images", { images });
  },
  regenerateLastMessage(
    conversationId: string,
    samplingOverrides?: SamplingOverrides,
  ): Promise<string> {
    return callIpc<string>("regenerate_last_message", {
      conversationId,
      samplingOverrides: samplingOverrides ?? null,
    });
  },
  abortGeneration(requestId: string): Promise<void> {
    return callIpc<void>("abort_generation", { requestId });
  },
  getModelProfile(modelId: string): Promise<ModelProfile> {
    return callIpc<ModelProfile>("get_model_profile", { modelId });
  },
};
