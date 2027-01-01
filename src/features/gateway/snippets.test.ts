import { describe, expect, it } from "vitest";
import { buildAgentLaunchCommands, buildGatewaySnippets } from "./snippets";

describe("gateway config snippets", () => {
  it("generates valid configs for OpenCode, CC Switch, Magpie, and Cursor", () => {
    const list = buildGatewaySnippets({
      baseUrl: "http://127.0.0.1:11435",
      apiKey: "secret-k",
      modelName: "Qwen3-8B",
    });
    expect(list.map((s) => s.id)).toEqual(["opencode", "ccswitch", "magpie", "cursor"]);

    const opencodeJson = JSON.parse(list[0].content);
    expect(opencodeJson.provider.openloka.options.baseURL).toBe("http://127.0.1:11435/v1".replace("127.0.1", "127.0.0.1"));
    expect(opencodeJson.provider.openloka.options.apiKey).toBe("secret-k");
    expect(opencodeJson.provider.openloka.models["Qwen3-8B"].name).toBe("Qwen3-8B");
    expect(list[1].content).toContain("Anthropic Messages");
    expect(list[2].content).toContain("ANTHROPIC_BASE_URL=http://127.0.0.1:11435");
    expect(list[3].content).toContain("Override OpenAI Base URL: http://127.0.0.1:11435/v1");
  });

  it("generates 1-click PowerShell and Bash agent launch commands with Lean Mode", () => {
    const psStd = buildAgentLaunchCommands({
      baseUrl: "http://127.0.0.1:11435/",
      apiKey: "",
      modelName: "Qwen4-35B-A3B",
      shell: "powershell",
      lean: false,
    });
    expect(psStd.map((s) => s.id)).toEqual([
      "launch-claude",
      "launch-codex",
      "launch-opencode",
    ]);
    expect(psStd[0].content).toContain("$env:ANTHROPIC_BASE_URL='http://127.0.0.1:11435'");
    expect(psStd[0].content).toContain("claude --model 'Qwen4-35B-A3B'");
    expect(psStd[0].content).not.toContain("--tools");
    expect(psStd[1].content).toContain("$env:OPENAI_BASE_URL='http://127.0.0.1:11435/v1'");
    expect(psStd[2].content).toContain("opencode -m 'openloka/Qwen4-35B-A3B'");

    const bashLean = buildAgentLaunchCommands({
      baseUrl: "http://127.0.0.1:11435",
      apiKey: "k'1",
      modelName: "Qwen3-8B",
      shell: "bash",
      lean: true,
    });
    expect(bashLean[0].content).toContain("ANTHROPIC_AUTH_TOKEN='k'\\''1'");
    expect(bashLean[0].content).toContain("--tools 'Bash,Read,Edit,Write,Glob,Grep'");
    expect(bashLean[1].content).toContain("-c 'tools.web_search=false'");
    expect(bashLean[2].content).toContain('"small_model":"openloka/Qwen3-8B"');
  });
});
