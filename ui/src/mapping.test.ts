import { applyEvent, basename, describeTool, elapsed, focusSession, permissionDetail, resolvePermission,
  visibleSessions, type Sessions } from "./mapping";

const S = "s1";
const ev = (name: string, extra: Record<string, unknown> = {}) =>
  ({ hook_event_name: name, session_id: S, cwd: "C:\\code\\shop", ...extra });

describe("tool text", () => {
  it.each([
    ["Read", { file_path: "/p/README.md" }, "Reading README.md", "reading"],
    ["Edit", { file_path: "C:\\p\\src\\app.ts" }, "Editing app.ts", "editing"],
    ["Write", { file_path: "notes.txt" }, "Editing notes.txt", "editing"],
    ["Bash", { command: "npm test" }, "Running npm test", "running"],
    ["Grep", { pattern: "x" }, "Searching", "reading"],
    ["Glob", {}, "Searching", "reading"],
    ["WebFetch", { url: "https://x" }, "Browsing", "browsing"],
    ["WebSearch", { query: "x" }, "Browsing", "browsing"],
    ["Task", {}, "Working with a helper", "helper"],
    ["mcp__github__create_issue", {}, "Using create issue", "running"],
    ["SomethingNew", {}, "SomethingNew", "running"],
  ])("%s", (tool, input, text, mood) => {
    const d = describeTool(tool, input);
    expect(d.text).toBe(text);
    expect(d.mood).toBe(mood);
  });

  it("long commands are cut to 40 characters", () => {
    const d = describeTool("Bash", { command: "npx playwright test --project=chromium --reporter=line --workers=4" });
    expect(d.text.length).toBeLessThanOrEqual("Running ".length + 40);
    expect(d.text.endsWith("…")).toBe(true);
  });

  it("basename works for Windows and Unix paths", () => {
    expect(basename("C:\\a\\b\\c.txt")).toBe("c.txt");
    expect(basename("/a/b/")).toBe("b");
    expect(basename(undefined)).toBe("");
  });
});

describe("a session from start to finish", () => {
  it("follows the acceptance test", () => {
    let s: Sessions = {};
    s = applyEvent(s, ev("SessionStart", { source: "startup" }), 0);
    expect(s[S].project).toBe("shop");
    s = applyEvent(s, ev("UserPromptSubmit", { prompt: "read README.md, run the tests and fix one" }), 1000);
    expect([s[S].mood, s[S].text]).toEqual(["thinking", "Thinking"]);
    s = applyEvent(s, ev("PreToolUse", { tool_name: "Read", tool_input: { file_path: "/p/README.md" } }), 2000);
    expect([s[S].mood, s[S].text]).toEqual(["reading", "Reading README.md"]);
    s = applyEvent(s, ev("PostToolUse", { tool_name: "Read", tool_input: { file_path: "/p/README.md" } }), 2500);
    expect(s[S].steps.at(-1)?.ok).toBe(true);
    s = applyEvent(s, ev("PreToolUse", { tool_name: "Bash", tool_input: { command: "npm test" } }), 3000);
    expect([s[S].mood, s[S].text]).toEqual(["running", "Running npm test"]);
    s = applyEvent(s, ev("PreToolUse", { tool_name: "Edit", tool_input: { file_path: "/p/src/sum.ts" } }), 4000);
    expect(s[S].mood).toBe("editing");
    s = applyEvent(s, ev("Stop", { last_assistant_message: "Fixed the off-by-one in sum()." }), 5000);
    expect([s[S].mood, s[S].text, s[S].finished]).toEqual(["done", "Done", true]);
    expect(s[S].steps.at(-1)?.text).toBe("Fixed the off-by-one in sum().");
    s = applyEvent(s, ev("SessionEnd", { reason: "prompt_input_exit" }), 6000);
    expect(s[S]).toBeUndefined();
  });

  it("does not change the old state", () => {
    const a: Sessions = applyEvent({}, ev("SessionStart"), 0);
    const b = applyEvent(a, ev("UserPromptSubmit", { prompt: "hi" }), 1);
    expect(a[S].mood).toBe("idle");
    expect(b[S].mood).toBe("thinking");
  });

  it("keeps only the last 10 steps", () => {
    let s: Sessions = {};
    for (let i = 0; i < 25; i++) s = applyEvent(s, ev("PreToolUse", { tool_name: "Read", tool_input: { file_path: `f${i}` } }), i);
    expect(s[S].steps).toHaveLength(10);
    expect(s[S].steps[9].text).toBe("Reading f24");
  });

  it("a failed tool makes Bit sad", () => {
    let s = applyEvent({}, ev("PreToolUse", { tool_name: "Bash", tool_input: { command: "npm test" } }), 0);
    s = applyEvent(s, ev("PostToolUseFailure", { tool_name: "Bash", tool_input: { command: "npm test" } }), 1);
    expect(s[S].mood).toBe("error");
    expect(s[S].steps.at(-1)?.ok).toBe(false);
  });
});

describe("permission requests", () => {
  const ask = ev("PermissionRequest", { tool_name: "Bash", tool_input: { command: "rm -rf node_modules" }, request_id: "r1" });

  it("shows a card and waits", () => {
    const s = applyEvent({}, ask, 0);
    expect(s[S].mood).toBe("waiting");
    expect(s[S].pending).toMatchObject({ id: "r1", tool: "Bash", summary: "Run rm -rf node_modules", full: "rm -rf node_modules" });
    expect(focusSession(s)?.id).toBe(S);
  });

  it("allow, deny and ask", () => {
    const s = applyEvent({}, ask, 0);
    const allowed = resolvePermission(s, "r1", "allow");
    expect(allowed[S].pending).toBeUndefined();
    expect(allowed[S].steps.at(-1)?.text).toBe("Allowed: Run rm -rf node_modules");
    expect(resolvePermission(s, "r1", "deny")[S].mood).toBe("denied");
    expect(resolvePermission(s, "r1", "ask")[S].text).toBe("Answer in the terminal");
    expect(resolvePermission(s, "other", "allow")[S].pending).toBeDefined();
  });

  it("the waiting session comes to the front", () => {
    let s = applyEvent({}, ask, 0);
    s = applyEvent(s, { hook_event_name: "PreToolUse", session_id: "s2", cwd: "/p/api", tool_name: "Read", tool_input: {} }, 10);
    expect(focusSession(s)?.id).toBe(S);
  });

  it("non-command requests show the file or JSON", () => {
    expect(permissionDetail("Write", { file_path: "/p/.env" }).full).toBe("/p/.env");
    expect(permissionDetail("mcp__x__y", { a: 1 }).full).toContain('"a": 1');
    expect(permissionDetail("Edit", { file_path: "/p/cart.ts" }).summary).toBe("Edit cart.ts");
    expect(permissionDetail("Read", { file_path: "/p/a.md" }).summary).toBe("Read a.md");
  });
});

describe("several sessions and hiding", () => {
  it("lists recent sessions, hides quiet ones", () => {
    let s = applyEvent({}, ev("SessionStart"), 0);
    s = applyEvent(s, { hook_event_name: "SessionStart", session_id: "s2", cwd: "/p/api" }, 1000);
    expect(visibleSessions(s, 2000).map((x) => x.project)).toEqual(["api", "shop"]);
    expect(visibleSessions(s, 6 * 60 * 1000)).toEqual([]);
  });

  it("elapsed time reads well", () => {
    expect(elapsed(4000)).toBe("4s");
    expect(elapsed(125000)).toBe("2m 5s");
    expect(elapsed(3 * 3600000 + 60000)).toBe("3h 1m");
  });
});
