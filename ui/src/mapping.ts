// Turns Claude Code hook events into what the island shows: a mood for Bit, a short
// line of text, and a list of recent steps per session. Pure functions, easy to test.

export type Mood =
  | "idle" | "thinking" | "reading" | "editing" | "running" | "browsing"
  | "helper" | "waiting" | "done" | "error" | "denied";

export interface HookEvent {
  hook_event_name: string;
  session_id?: string;
  cwd?: string;
  tool_name?: string;
  tool_input?: Record<string, unknown>;
  tool_response?: unknown;
  prompt?: string;
  message?: string;
  notification_type?: string;
  last_assistant_message?: string;
  source?: string;
  reason?: string;
  error?: string;
  /** added by the app for permission requests */
  request_id?: string;
}

export interface Step {
  t: number;
  icon: string;
  text: string;
  mood: Mood;
  ok?: boolean;
}

export interface PendingPermission {
  id: string;
  tool: string;
  summary: string;
  full: string;
  since: number;
}

export interface Session {
  id: string;
  project: string;
  mood: Mood;
  text: string;
  startedAt: number;
  lastAt: number;
  steps: Step[];
  pending?: PendingPermission;
  finished: boolean;
}

export type Sessions = Record<string, Session>;

const MAX_STEPS = 10;

export function basename(path: unknown): string {
  if (typeof path !== "string" || !path) return "";
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function shorten(text: string, max: number): string {
  const one = text.replace(/\s+/g, " ").trim();
  return one.length > max ? one.slice(0, max - 1).trimEnd() + "…" : one;
}

const str = (v: unknown) => (typeof v === "string" ? v : "");

/** What a tool call looks like in one line, with Bit's mood and an icon. */
export function describeTool(tool: string, input: Record<string, unknown> = {}): { text: string; mood: Mood; icon: string } {
  const file = basename(input.file_path ?? input.notebook_path ?? input.path);
  switch (tool) {
    case "Read":
      return { text: `Reading ${file || "a file"}`, mood: "reading", icon: "📖" };
    case "Edit": case "MultiEdit": case "Write": case "NotebookEdit":
      return { text: `Editing ${file || "a file"}`, mood: "editing", icon: "✏️" };
    case "Bash": case "PowerShell":
      return { text: `Running ${shorten(str(input.command), 40) || "a command"}`, mood: "running", icon: "⚡" };
    case "Grep": case "Glob": case "LS":
      return { text: "Searching", mood: "reading", icon: "🔎" };
    case "WebFetch": case "WebSearch":
      return { text: "Browsing", mood: "browsing", icon: "🌐" };
    case "Task": case "Agent":
      return { text: "Working with a helper", mood: "helper", icon: "🤝" };
    case "TodoWrite": case "TaskCreate": case "TaskUpdate":
      return { text: "Planning", mood: "thinking", icon: "📝" };
  }
  const mcp = /^mcp__(.+?)__(.+)$/.exec(tool);
  if (mcp) return { text: `Using ${mcp[2].replace(/_/g, " ")}`, mood: "running", icon: "🔌" };
  return { text: tool || "Working", mood: "running", icon: "⚙️" };
}

/** The full request, for "show full" on a permission card. */
const VERBS: Record<string, string> = {
  Reading: "Read", Editing: "Edit", Searching: "Search", Browsing: "Open", Using: "Use", Running: "Run", Working: "Work",
};
/** "Editing cart.ts" -> "Edit cart.ts" (the card reads "Claude Code wants to ..."). */
const imperative = (text: string) => text.replace(/^(\w+)/, (w) => VERBS[w] ?? w);

export function permissionDetail(tool: string, input: Record<string, unknown> = {}): { summary: string; full: string } {
  const full = tool === "Bash" || tool === "PowerShell" ? str(input.command)
    : input.file_path ? str(input.file_path)
    : input.url ? str(input.url)
    : JSON.stringify(input, null, 2);
  const d = describeTool(tool, input);
  const summary = tool === "Bash" || tool === "PowerShell" ? `Run ${shorten(str(input.command), 60)}` : imperative(d.text);
  return { summary, full };
}

function session(sessions: Sessions, ev: HookEvent, now: number): Session {
  const id = ev.session_id || "default";
  const existing = sessions[id];
  if (existing) {
    if (!existing.project && ev.cwd) existing.project = basename(ev.cwd);
    return existing;
  }
  const s: Session = {
    id, project: basename(ev.cwd) || "Claude Code", mood: "idle", text: "Ready",
    startedAt: now, lastAt: now, steps: [], finished: false,
  };
  sessions[id] = s;
  return s;
}

function push(s: Session, step: Step) {
  s.steps.push(step);
  if (s.steps.length > MAX_STEPS) s.steps.splice(0, s.steps.length - MAX_STEPS);
}

/** Apply one hook event. Returns a new Sessions object (the old one is not changed). */
export function applyEvent(prev: Sessions, ev: HookEvent, now = Date.now()): Sessions {
  const sessions: Sessions = structuredClone(prev);
  const name = ev.hook_event_name;
  if (name === "SessionEnd") {
    delete sessions[ev.session_id || "default"];
    return sessions;
  }
  const s = session(sessions, ev, now);
  s.lastAt = now;
  if (s.finished && name !== "Stop") {
    s.finished = false;
    s.startedAt = now; // a new piece of work starts the clock again
  }
  switch (name) {
    case "SessionStart":
      s.mood = "idle";
      s.text = ev.source === "resume" ? "Session resumed" : "Session started";
      break;
    case "UserPromptSubmit":
      s.mood = "thinking";
      s.text = "Thinking";
      push(s, { t: now, icon: "💬", text: shorten(ev.prompt || "New request", 70), mood: "thinking" });
      break;
    case "PreToolUse": {
      const d = describeTool(ev.tool_name || "", ev.tool_input);
      s.mood = d.mood;
      s.text = d.text;
      push(s, { t: now, icon: d.icon, text: d.text, mood: d.mood });
      break;
    }
    case "PostToolUse": {
      const d = describeTool(ev.tool_name || "", ev.tool_input);
      const last = [...s.steps].reverse().find((x) => x.text === d.text && x.ok === undefined);
      if (last) last.ok = true;
      break;
    }
    case "PostToolUseFailure": {
      const d = describeTool(ev.tool_name || "", ev.tool_input);
      const last = [...s.steps].reverse().find((x) => x.text === d.text && x.ok === undefined);
      if (last) last.ok = false;
      else push(s, { t: now, icon: "⚠️", text: d.text, mood: "error", ok: false });
      s.mood = "error";
      s.text = `Failed: ${d.text.toLowerCase()}`;
      break;
    }
    case "PermissionRequest": {
      const tool = ev.tool_name || "";
      const { summary, full } = permissionDetail(tool, ev.tool_input);
      s.mood = "waiting";
      s.text = "Waiting for you";
      s.pending = { id: ev.request_id || `${now}`, tool, summary, full, since: now };
      push(s, { t: now, icon: "✋", text: `Asks: ${summary}`, mood: "waiting" });
      break;
    }
    case "Notification":
      if (ev.notification_type === "idle_prompt") {
        s.mood = "waiting";
        s.text = "Waiting for you";
      } else if (ev.notification_type !== "permission_prompt" && ev.message) {
        push(s, { t: now, icon: "🔔", text: shorten(ev.message, 70), mood: s.mood });
      }
      break;
    case "SubagentStop":
      push(s, { t: now, icon: "🤝", text: "Helper finished", mood: "helper", ok: true });
      break;
    case "Stop":
      s.mood = "done";
      s.text = "Done";
      s.finished = true;
      s.pending = undefined;
      push(s, { t: now, icon: "✅", text: shorten(ev.last_assistant_message || "Finished", 90), mood: "done", ok: true });
      break;
  }
  return sessions;
}

/** You answered (or it timed out): clear the card and show what happened. */
export function resolvePermission(prev: Sessions, requestId: string, decision: "allow" | "deny" | "ask", now = Date.now()): Sessions {
  const sessions: Sessions = structuredClone(prev);
  for (const s of Object.values(sessions)) {
    if (s.pending?.id !== requestId) continue;
    const what = s.pending.summary;
    s.pending = undefined;
    if (decision === "allow") {
      s.mood = "running";
      s.text = what;
      push(s, { t: now, icon: "👍", text: `Allowed: ${what}`, mood: "running", ok: true });
    } else if (decision === "deny") {
      s.mood = "denied";
      s.text = "Denied";
      push(s, { t: now, icon: "🚫", text: `Denied: ${what}`, mood: "denied", ok: false });
    } else {
      s.mood = "waiting";
      s.text = "Answer in the terminal";
    }
  }
  return sessions;
}

/** The session that should be in front: one waiting for you, else the most recent. */
export function focusSession(sessions: Sessions): Session | undefined {
  const all = Object.values(sessions);
  return all.find((s) => s.pending) ?? all.sort((a, b) => b.lastAt - a.lastAt)[0];
}

/** Sessions quiet for this long are hidden (ms). */
export const IDLE_HIDE_MS = 5 * 60 * 1000;

export function visibleSessions(sessions: Sessions, now = Date.now()): Session[] {
  return Object.values(sessions)
    .filter((s) => s.pending || now - s.lastAt < IDLE_HIDE_MS)
    .sort((a, b) => b.lastAt - a.lastAt);
}

export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}
