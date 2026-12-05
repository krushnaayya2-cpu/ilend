// A pretend Claude Code session, for the preview page and `npm run dev`.
import type { FakeBridge } from "./bridge";
import type { HookEvent } from "./mapping";

const base = { session_id: "demo", cwd: "C:\\code\\shop" };

export const DEMO_STEPS: [number, HookEvent][] = [
  [0, { ...base, hook_event_name: "SessionStart", source: "startup" }],
  [900, { ...base, hook_event_name: "UserPromptSubmit", prompt: "read README.md, run the tests and fix one failing test" }],
  [2400, { ...base, hook_event_name: "PreToolUse", tool_name: "Read", tool_input: { file_path: "C:\\code\\shop\\README.md" } }],
  [3300, { ...base, hook_event_name: "PostToolUse", tool_name: "Read", tool_input: { file_path: "C:\\code\\shop\\README.md" } }],
  [3600, { ...base, hook_event_name: "PermissionRequest", request_id: "demo-1", tool_name: "Bash", tool_input: { command: "npm test" } }],
  [6500, { ...base, hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: { command: "npm test" } }],
  [8200, { ...base, hook_event_name: "PostToolUse", tool_name: "Bash", tool_input: { command: "npm test" } }],
  [8600, { ...base, hook_event_name: "PreToolUse", tool_name: "Edit", tool_input: { file_path: "C:\\code\\shop\\src\\cart.ts" } }],
  [10200, { ...base, hook_event_name: "PostToolUse", tool_name: "Edit", tool_input: { file_path: "C:\\code\\shop\\src\\cart.ts" } }],
  [10600, { ...base, hook_event_name: "Stop", last_assistant_message: "Fixed the rounding bug in cart total; all 42 tests pass." }],
];

export function demoScript(bridge: FakeBridge, loop = true) {
  const run = () => {
    for (const [at, ev] of DEMO_STEPS) {
      setTimeout(() => {
        bridge.emit(ev);
        if (ev.hook_event_name === "PermissionRequest") setTimeout(() => bridge.decide("demo-1", "allow"), 2200);
      }, at);
    }
    if (loop) setTimeout(run, 16000);
  };
  run();
}
