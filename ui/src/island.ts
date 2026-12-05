// The island: a pill at the top of the screen with Bit on the left. It grows to show
// recent steps, other sessions and permission requests.

import { Bit } from "./bit";
import { DEFAULT_SETTINGS, type Bridge, type Settings } from "./bridge";
import { applyEvent, elapsed, focusSession, resolvePermission, visibleSessions, type HookEvent, type Mood, type Sessions,
  type Session } from "./mapping";
import { configureSounds, play } from "./sounds";

const COLLAPSED = { w: 300, h: 44 };
const EXPANDED_W = 440;
const MARGIN = 18; // room for the glow and shadow around the pill

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
const clock = (t: number) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });

export interface IslandOptions {
  /** Keep it expanded (the preview page). */
  pinned?: boolean;
  now?: () => number;
}

export function mountIsland(host: HTMLElement, bridge: Bridge, opts: IslandOptions = {}) {
  const now = opts.now ?? Date.now;
  let sessions: Sessions = {};
  let settings: Settings = { ...DEFAULT_SETTINGS };
  let expanded = !!opts.pinned;
  let hoverTimer = 0;
  let leaveTimer = 0;
  let lastText = "";
  let showFull = false;
  let lastSize = "";
  const startedAt = now();

  host.innerHTML = `
    <div class="island collapsed" role="status" aria-live="polite">
      <div class="glow"></div>
      <div class="main">
        <div class="bit-slot"></div>
        <div class="line"><span class="text">Ready</span></div>
        <span class="badge" hidden></span>
      </div>
      <div class="more">
        <div class="meta"><span class="project"></span><span class="dot">·</span><span class="elapsed"></span></div>
        <div class="perm" hidden>
          <div class="perm-title">Claude Code wants to</div>
          <div class="perm-summary"></div>
          <pre class="perm-full" hidden></pre>
          <button class="link show-full" type="button">Show full</button>
          <div class="perm-buttons">
            <button class="allow" type="button">Allow <kbd>Ctrl⇧Y</kbd></button>
            <button class="deny" type="button">Deny <kbd>Ctrl⇧N</kbd></button>
            <button class="terminal" type="button">In terminal</button>
          </div>
          <div class="perm-timer"><i></i></div>
        </div>
        <ul class="steps"></ul>
        <div class="others"></div>
      </div>
      <div class="bubble" hidden></div>
    </div>`;

  const $ = <T extends HTMLElement>(sel: string) => host.querySelector<T>(sel)!;
  const island = $(".island");
  const bit = new Bit($(".bit-slot"), { size: 30 });
  const miniBits = new Map<string, Bit>();

  // --- interaction -------------------------------------------------------------
  island.addEventListener("mouseenter", () => {
    window.clearTimeout(leaveTimer);
    hoverTimer = window.setTimeout(() => setExpanded(true), 220);
  });
  island.addEventListener("mouseleave", () => {
    window.clearTimeout(hoverTimer);
    bit.lookAt(null);
    leaveTimer = window.setTimeout(() => {
      if (!opts.pinned && !focusSession(sessions)?.pending) setExpanded(false);
    }, 650);
  });
  island.addEventListener("mousemove", (e) => bit.lookAt(e.clientX, e.clientY));
  bit.el.addEventListener("click", (e) => {
    e.stopPropagation();
    bit.react("click");
    setExpanded(!expanded || !!opts.pinned);
  });
  bit.el.addEventListener("dblclick", (e) => {
    e.stopPropagation();
    say(bit.react("poke") ?? "");
  });
  $(".allow").addEventListener("click", () => answer("allow"));
  $(".deny").addEventListener("click", () => answer("deny"));
  $(".terminal").addEventListener("click", () => answer("ask"));
  $(".show-full").addEventListener("click", () => { showFull = !showFull; render(); });

  // drag sideways
  let dragX: number | null = null;
  $(".main").addEventListener("pointerdown", (e) => {
    if ((e.target as HTMLElement).closest(".bit-wrap")) return;
    dragX = e.screenX;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  });
  $(".main").addEventListener("pointermove", (e) => {
    if (dragX === null) return;
    const dx = e.screenX - dragX;
    if (Math.abs(dx) >= 2) { bridge.moveBy(dx); dragX = e.screenX; }
  });
  $(".main").addEventListener("pointerup", () => { dragX = null; });

  function answer(decision: "allow" | "deny" | "ask") {
    const p = focusSession(sessions)?.pending;
    if (!p) return;
    bit.react(decision === "allow" ? "allow" : decision === "deny" ? "deny" : "click");
    bridge.decide(p.id, decision);
  }

  function say(text: string) {
    if (!text) return;
    const b = $(".bubble");
    b.textContent = text;
    b.hidden = false;
    b.animate([{ opacity: 0, transform: "translate(-50%, -4px) scale(.9)" }, { opacity: 1, transform: "translate(-50%, 0) scale(1)" }],
      { duration: 220, easing: "cubic-bezier(.34,1.56,.64,1)" });
    window.setTimeout(() => { b.hidden = true; }, 2200);
  }

  function setExpanded(on: boolean) {
    if (expanded === on) return;
    expanded = on;
    render();
  }

  // --- events from the app -------------------------------------------------------
  bridge.onEvent((ev: HookEvent) => {
    const before = focusSession(sessions);
    sessions = applyEvent(sessions, ev, now());
    if (settings.paused) return render();
    const s = sessions[ev.session_id || "default"];
    if (ev.hook_event_name === "PermissionRequest") {
      play("permission");
      showFull = false;
      setExpanded(true);
    } else if (ev.hook_event_name === "Stop") {
      play("done");
    } else if (ev.hook_event_name === "PostToolUseFailure") {
      play("error");
    }
    if (s && before?.id !== s.id && !s.pending) bit.lookAt(null);
    render();
  });
  bridge.onResolved((id, decision) => {
    sessions = resolvePermission(sessions, id, decision, now());
    if (!opts.pinned && !island.matches(":hover")) setExpanded(false);
    render();
  });
  bridge.onSettings((s) => {
    settings = s;
    configureSounds({ enabled: s.sounds, volume: s.volume });
    document.documentElement.dataset.theme = s.theme;
    render();
  });

  // --- drawing ---------------------------------------------------------------------
  function render() {
    const focus = focusSession(sessions);
    const mood: Mood = focus?.mood ?? "idle";
    bit.setMood(mood);
    island.dataset.mood = mood;
    island.classList.toggle("collapsed", !expanded);
    island.classList.toggle("expanded", expanded);
    island.classList.toggle("asking", !!focus?.pending);

    const text = settings.paused ? "Paused" : focus ? focus.text : "Ready";
    if (text !== lastText) {
      const el = $(".text");
      el.textContent = text;
      el.classList.toggle("thinking", mood === "thinking");
      el.classList.toggle("ticker", mood === "reading" && text.length > 26);
      el.animate([{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "translateY(0)" }],
        { duration: 220, easing: "cubic-bezier(.2,.8,.3,1)" });
      lastText = text;
    }
    const visible = visibleSessions(sessions, now());
    const badge = $(".badge");
    badge.hidden = visible.length < 2;
    badge.textContent = `${visible.length}`;

    // expanded part
    $(".project").textContent = focus?.project ?? "No session yet";
    $(".elapsed").textContent = focus ? elapsed(now() - focus.startedAt) : "";
    renderPermission(focus);
    $(".steps").innerHTML = (focus?.steps ?? []).slice().reverse().map((s) => `
      <li class="${s.ok === false ? "failed" : ""}" style="--c: var(--mood-${s.mood})">
        <span class="icon">${s.icon}</span><span class="what">${esc(s.text)}</span>
        <span class="when">${s.ok === true ? "✓" : s.ok === false ? "✕" : ""} ${clock(s.t)}</span>
      </li>`).join("") || `<li class="empty">Nothing yet. Start Claude Code and I'll show what it does.</li>`;
    renderOthers(visible.filter((s) => s.id !== focus?.id));
    resize();
    // shown while something happened in the last 5 minutes (and for 5 minutes after AgentBar starts)
    bridge.setVisible(!!opts.pinned || visible.length > 0 || now() - startedAt < 5 * 60 * 1000);
  }

  function renderPermission(focus?: Session) {
    const box = $(".perm");
    const p = focus?.pending;
    box.hidden = !p;
    if (!p) return;
    $(".perm-summary").textContent = p.summary;
    const full = $<HTMLPreElement>(".perm-full");
    full.textContent = p.full;
    full.hidden = !showFull;
    $(".show-full").textContent = showFull ? "Hide" : "Show full";
    $(".show-full").hidden = p.full.length < 40 && p.full === p.summary.replace(/^Run /, "");
    const bar = box.querySelector<HTMLElement>(".perm-timer i")!;
    const total = settings.approvalTimeout * 1000;
    const left = Math.max(0, total - (now() - p.since));
    bar.getAnimations().forEach((a) => a.cancel());
    bar.animate([{ transform: `scaleX(${left / total})` }, { transform: "scaleX(0)" }], { duration: left, fill: "forwards" });
  }

  function renderOthers(list: Session[]) {
    const box = $(".others");
    for (const [id, b] of miniBits) if (!list.some((s) => s.id === id)) { b.destroy(); miniBits.delete(id); }
    box.querySelectorAll(".other").forEach((row) => {
      if (!list.some((s) => s.id === (row as HTMLElement).dataset.id)) row.remove();
    });
    for (const s of list) {
      let row = box.querySelector<HTMLElement>(`.other[data-id="${CSS.escape(s.id)}"]`);
      if (!row) {
        row = document.createElement("div");
        row.className = "other";
        row.dataset.id = s.id;
        row.innerHTML = `<span class="mini"></span><span class="proj"></span><span class="what"></span>`;
        box.appendChild(row);
        miniBits.set(s.id, new Bit(row.querySelector(".mini")!, { size: 18, interactive: false }));
      }
      miniBits.get(s.id)!.setMood(s.mood);
      row.querySelector(".proj")!.textContent = s.project;
      row.querySelector(".what")!.textContent = s.pending ? "Needs you" : s.text;
    }
    box.hidden = list.length === 0;
  }

  function resize() {
    const w = expanded ? EXPANDED_W : COLLAPSED.w;
    const h = expanded ? Math.min(420, $(".main").offsetHeight + $(".more").scrollHeight + 6) : COLLAPSED.h;
    island.style.setProperty("--w", `${w}px`);
    island.style.setProperty("--h", `${h}px`);
    const key = `${w}x${h}`;
    if (key === lastSize) return;
    const grow = !lastSize || w * h > Number(lastSize.split("x")[0]) * Number(lastSize.split("x")[1]);
    lastSize = key;
    // grow the window first (it's transparent), shrink it after the pill has animated
    if (grow) bridge.resize(w + MARGIN * 2, h + MARGIN * 2);
    else window.setTimeout(() => lastSize === key && bridge.resize(w + MARGIN * 2, h + MARGIN * 2), 280);
  }

  // the clock in the expanded view
  window.setInterval(() => {
    if (expanded) $(".elapsed").textContent = focusSession(sessions) ? elapsed(now() - focusSession(sessions)!.startedAt) : "";
  }, 1000);
  // sessions that went quiet are hidden after 5 minutes
  window.setInterval(render, 30_000);

  render();
  bridge.ready();
  return { bit, get sessions() { return sessions; }, setExpanded, answer };
}
