// How the island talks to the AgentBar app (Tauri), or to a fake one in the preview page.

import type { HookEvent } from "./mapping";

export interface Settings {
  sounds: boolean;
  volume: number;
  approvalTimeout: number;
  paused: boolean;
  theme: "dark" | "system";
}

export const DEFAULT_SETTINGS: Settings = { sounds: true, volume: 0.5, approvalTimeout: 60, paused: false, theme: "dark" };

export interface Bridge {
  onEvent(cb: (ev: HookEvent) => void): void;
  onResolved(cb: (id: string, decision: "allow" | "deny" | "ask") => void): void;
  onSettings(cb: (s: Settings) => void): void;
  decide(id: string, decision: "allow" | "deny" | "ask"): void;
  resize(width: number, height: number): void;
  moveBy(dx: number): void;
  setVisible(visible: boolean): void;
  ready(): void;
}

export const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function tauriBridge(): Promise<Bridge> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const call = (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args).catch((e) => console.warn(cmd, e));
  return {
    onEvent: (cb) => void listen<HookEvent>("agent-event", (e) => cb(e.payload)),
    onResolved: (cb) => void listen<{ id: string; decision: "allow" | "deny" | "ask" }>("permission-resolved",
      (e) => cb(e.payload.id, e.payload.decision)),
    onSettings: (cb) => void listen<Settings>("settings", (e) => cb(e.payload)),
    decide: (id, decision) => void call("decide", { id, decision }),
    resize: (width, height) => void call("set_island_size", { width, height }),
    moveBy: (dx) => void call("move_island", { dx }),
    setVisible: (visible) => void call("set_island_visible", { visible }),
    ready: () => void call("island_ready"),
  };
}

/** A bridge with no app behind it: the preview page drives it by hand. */
export class FakeBridge implements Bridge {
  private eventCbs: ((ev: HookEvent) => void)[] = [];
  private resolvedCbs: ((id: string, d: "allow" | "deny" | "ask") => void)[] = [];
  private settingsCbs: ((s: Settings) => void)[] = [];
  decisions: [string, string][] = [];
  sizes: [number, number][] = [];

  onEvent(cb: (ev: HookEvent) => void) { this.eventCbs.push(cb); }
  onResolved(cb: (id: string, d: "allow" | "deny" | "ask") => void) { this.resolvedCbs.push(cb); }
  onSettings(cb: (s: Settings) => void) { this.settingsCbs.push(cb); }
  decide(id: string, decision: "allow" | "deny" | "ask") {
    this.decisions.push([id, decision]);
    setTimeout(() => this.resolvedCbs.forEach((cb) => cb(id, decision)), 0);
  }
  resize(w: number, h: number) { this.sizes.push([w, h]); }
  moveBy() {}
  setVisible() {}
  ready() {}

  emit(ev: HookEvent) { this.eventCbs.forEach((cb) => cb(ev)); }
  settings(s: Settings) { this.settingsCbs.forEach((cb) => cb(s)); }
}
