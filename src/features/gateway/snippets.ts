export type TerminalShell = "powershell" | "bash";

export interface GatewaySnippetParams {
  baseUrl: string;
  apiKey: string;
  modelName: string;
}

export interface AgentLaunchCommandParams extends GatewaySnippetParams {
  shell: TerminalShell;
  lean: boolean;
}

export interface ToolSnippet {
  id:
    | "opencode"
    | "ccswitch"
    | "magpie"
    | "cursor"
    | "launch-claude"
    | "launch-codex"
    | "launch-opencode";
  titleKey: string;
  protocolKey: string;
  content: string;
}

function psSingleQuote(val: string): string {
  return `'${val.replace(/'/g, "''")}'`;
}

function shSingleQuote(val: string): string {
  return `'${val.replace(/'/g, `'\\''`)}'`;
}

export function buildAgentLaunchCommands(params: AgentLaunchCommandParams): ToolSnippet[] {
  const base = params.baseUrl.replace(/\/$/, "");
  const key = params.apiKey.trim() || "openloka-local";
  const model = params.modelName.trim() || "openloka-local";
  const isPs = params.shell === "powershell";
  const q = isPs ? psSingleQuote : shSingleQuote;

  const claudeToolsArg = params.lean
    ? ` --tools ${q("Bash,Read,Edit,Write,Glob,Grep")}`
    : "";
  const claudeCmd = isPs
    ? `$env:ANTHROPIC_BASE_URL=${q(base)}; $env:ANTHROPIC_AUTH_TOKEN=${q(key)}; $env:ANTHROPIC_MODEL=${q(model)}; claude --model ${q(model)}${claudeToolsArg}`
    : `ANTHROPIC_BASE_URL=${q(base)} ANTHROPIC_AUTH_TOKEN=${q(key)} ANTHROPIC_MODEL=${q(model)} claude --model ${q(model)}${claudeToolsArg}`;

  const codexProviderSpec = `model_providers.openloka={name="OpenLoka",base_url="${base}/v1",env_key="OPENAI_API_KEY",wire_api="chat"}`;
  const codexLeanArg = params.lean ? ` -c ${q("tools.web_search=false")}` : "";
  const codexCmd = isPs
    ? `$env:OPENAI_BASE_URL=${q(`${base}/v1`)}; $env:OPENAI_API_KEY=${q(key)}; codex -m ${q(model)} -c ${q(codexProviderSpec)} -c ${q('model_provider="openloka"')}${codexLeanArg}`
    : `OPENAI_BASE_URL=${q(`${base}/v1`)} OPENAI_API_KEY=${q(key)} codex -m ${q(model)} -c ${q(codexProviderSpec)} -c ${q('model_provider="openloka"')}${codexLeanArg}`;

  const opencodePayload: Record<string, unknown> = {
    provider: {
      openloka: {
        npm: "@ai-sdk/openai-compatible",
        name: "OpenLoka Local",
        options: {
          baseURL: `${base}/v1`,
          apiKey: key,
        },
        models: {
          [model]: { name: model },
        },
      },
    },
    ...(params.lean ? { small_model: `openloka/${model}` } : {}),
  };
  const opencodeJsonCompact = JSON.stringify(opencodePayload);
  const opencodeModelRef = `openloka/${model}`;
  const opencodeCmd = isPs
    ? `$env:OPENCODE_CONFIG_CONTENT=${q(opencodeJsonCompact)}; opencode -m ${q(opencodeModelRef)}`
    : `OPENCODE_CONFIG_CONTENT=${q(opencodeJsonCompact)} opencode -m ${q(opencodeModelRef)}`;

  return [
    {
      id: "launch-claude",
      titleKey: "gateway.agents.claude",
      protocolKey: "gateway.protocolAnthropic",
      content: claudeCmd,
    },
    {
      id: "launch-codex",
      titleKey: "gateway.agents.codex",
      protocolKey: "gateway.protocolOpenAi",
      content: codexCmd,
    },
    {
      id: "launch-opencode",
      titleKey: "gateway.agents.opencode",
      protocolKey: "gateway.protocolOpenAi",
      content: opencodeCmd,
    },
  ];
}

export function buildGatewaySnippets(params: GatewaySnippetParams): ToolSnippet[] {
  const base = params.baseUrl.replace(/\/$/, "");
  const key = params.apiKey.trim() || "openloka-local";
  const model = params.modelName.trim() || "openloka-local";

  const opencode = JSON.stringify(
    {
      provider: {
        openloka: {
          npm: "@ai-sdk/openai-compatible",
          name: "OpenLoka Local",
          options: {
            baseURL: `${base}/v1`,
            apiKey: key,
          },
          models: {
            [model]: { name: model },
          },
        },
      },
    },
    null,
    2,
  );

  const ccswitch = [
    `Base URL: ${base}`,
    `Format: Anthropic Messages (tools + tool_use + thinking SSE supported)`,
    `OpenAI Compatible: ${base}/v1 (chat, completions, embeddings)`,
    `API Key: ${key}`,
    `Model: ${model}`,
  ].join("\n");

  const magpie = [
    `OPENAI_BASE_URL=${base}/v1`,
    `ANTHROPIC_BASE_URL=${base}`,
    `API_KEY=${key}`,
    `MODEL=${model}`,
  ].join("\n");

  const cursor = [
    `Override OpenAI Base URL: ${base}/v1`,
    `OpenAI API Key: ${key}`,
    `Model Name: ${model}`,
  ].join("\n");

  return [
    {
      id: "opencode",
      titleKey: "gateway.tools.opencode",
      protocolKey: "gateway.protocolOpenAi",
      content: opencode,
    },
    {
      id: "ccswitch",
      titleKey: "gateway.tools.ccswitch",
      protocolKey: "gateway.protocolAnthropic",
      content: ccswitch,
    },
    {
      id: "magpie",
      titleKey: "gateway.tools.magpie",
      protocolKey: "gateway.protocolBoth",
      content: magpie,
    },
    {
      id: "cursor",
      titleKey: "gateway.tools.cursor",
      protocolKey: "gateway.protocolOpenAi",
      content: cursor,
    },
  ];
}
