import { mountRobot } from "./robot.js";

const T = window.__TAURI__;
const invoke = T.core.invoke;
const listen = T.event.listen;
const appWindow = T.window.getCurrentWindow();

const $ = (id) => document.getElementById(id);
const island = $("island");
const robotSlot = $("robot");
const robot = mountRobot(robotSlot);

const SIZE_CLOSED = { w: 300, h: 56 };
const OPEN_WIDTH = 464;

let settings = { sound: true, notifications: true, glow: true, ask_provider: "claude", approval_timeout_secs: 300, mascot_name: "Pip" };
const sessions = new Map(); // session id -> { agent, project, state, text, sub, startedAt, ts }
const approvals = []; // activity objects waiting for a decision
const feed = []; // newest first
let pinned = false;
let askBusy = false;
let lastActivityAt = Date.now();
let flashMood = null; // { mood, until }
let toast = null; // { text, until }
let hooksConnected = true;

/* ---------------- window sizing ---------------- */

let isOpen = false;
let closeTimer = null;
let sizeTimer = null;

function fitWindow() {
  clearTimeout(sizeTimer);
  sizeTimer = setTimeout(() => {
    if (isOpen) {
      const h = Math.min(island.scrollHeight + 18, 460);
      invoke("set_bar_size", { width: OPEN_WIDTH, height: h });
    } else {
      invoke("set_bar_size", { width: SIZE_CLOSED.w, height: SIZE_CLOSED.h });
    }
  }, 30);
}

async function openPanel(tab) {
  clearTimeout(closeTimer);
  if (tab) selectTab(tab);
  if (isOpen) return fitWindow();
  isOpen = true;
  await invoke("set_bar_size", { width: OPEN_WIDTH, height: 420 });
  island.classList.add("open");
  fitWindow();
}

function closePanel() {
  if (!isOpen) return;
  isOpen = false;
  island.classList.remove("open");
  setTimeout(() => !isOpen && fitWindow(), 280);
}

function keepOpen() {
  return pinned || approvals.length > 0 || askBusy || island.contains(document.activeElement) && document.activeElement.tagName === "INPUT";
}

island.addEventListener("mouseenter", () => openPanel());
island.addEventListener("mouseleave", () => {
  clearTimeout(closeTimer);
  closeTimer = setTimeout(() => !keepOpen() && !dragging && closePanel(), 700);
});

/* ---------------- tabs ---------------- */

function selectTab(name) {
  document.querySelectorAll(".tab").forEach((b) => b.classList.toggle("active", b.dataset.tab === name));
  document.querySelectorAll(".tab-body").forEach((b) => b.classList.toggle("active", b.id === `tab-${name}`));
  if (name === "settings") refreshHooks();
  fitWindow();
}
document.querySelectorAll(".tab").forEach((b) => b.addEventListener("click", () => selectTab(b.dataset.tab)));
$("pin").addEventListener("click", () => {
  pinned = !pinned;
  $("pin").classList.toggle("on", pinned);
  $("pin").textContent = pinned ? "◆" : "◇";
});

/* ---------------- sound ---------------- */

let audio = null;
function tone(freq, start, dur, type = "sine", gain = 0.12) {
  const ctx = audio;
  const o = ctx.createOscillator();
  const g = ctx.createGain();
  o.type = type;
  o.frequency.value = freq;
  g.gain.setValueAtTime(0, ctx.currentTime + start);
  g.gain.linearRampToValueAtTime(gain, ctx.currentTime + start + 0.015);
  g.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + start + dur);
  o.connect(g).connect(ctx.destination);
  o.start(ctx.currentTime + start);
  o.stop(ctx.currentTime + start + dur + 0.05);
}
function chime(kind) {
  if (!settings.sound) return;
  try {
    audio = audio || new AudioContext();
    if (audio.state === "suspended") audio.resume();
    if (kind === "done") {
      // soft rising third + fifth
      tone(659.25, 0, 0.35);
      tone(830.61, 0.11, 0.35);
      tone(987.77, 0.22, 0.6);
    } else if (kind === "wait") {
      tone(880, 0, 0.12, "triangle", 0.14);
      tone(880, 0.18, 0.12, "triangle", 0.14);
      tone(1174.66, 0.36, 0.3, "triangle", 0.14);
    } else if (kind === "error") {
      tone(311.13, 0, 0.25, "sawtooth", 0.06);
      tone(233.08, 0.18, 0.4, "sawtooth", 0.06);
    } else if (kind === "snap") {
      tone(1318.5, 0, 0.08, "square", 0.05);
    }
  } catch {
    /* audio is optional */
  }
}

/* ---------------- activity ---------------- */

const ICONS = { read: "R", edit: "E", command: "›", search: "S", web: "W", agent: "A", prompt: "“", done: "✓", error: "!", attention: "!", other: "·", session: "·" };

function ago(ts) {
  const s = Math.max(0, Math.round((Date.now() - ts) / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  return `${Math.floor(s / 3600)}h`;
}
function fmtElapsed(ms) {
  const s = Math.floor(ms / 1000);
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, "0")}s`;
}
const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const agentName = (a) => (a === "codex" ? "Codex" : "Claude");

function session(a) {
  let s = sessions.get(a.session);
  if (!s) {
    s = { agent: a.agent, project: a.project, state: "idle", text: "", sub: "", startedAt: a.ts, ts: a.ts };
    sessions.set(a.session, s);
  }
  s.ts = a.ts;
  if (a.project) s.project = a.project;
  return s;
}

function addFeed(a, status) {
  feed.unshift({ ...a, status });
  if (feed.length > 80) feed.pop();
}

function markFeed(a, status) {
  const row = feed.find((r) => r.session === a.session && r.status === "running" && r.tool === a.tool);
  if (row) row.status = status;
}

function onActivity(a) {
  lastActivityAt = Date.now();
  const s = session(a);
  switch (a.event) {
    case "UserPromptSubmit":
      s.state = "thinking";
      s.text = "Thinking…";
      s.sub = a.summary;
      s.startedAt = a.ts;
      addFeed(a, "");
      break;
    case "PreToolUse":
      if (s.state !== "waiting") s.state = "working";
      if (s.state === "idle" || s.state === "done") s.startedAt = a.ts;
      s.text = a.summary;
      addFeed(a, "running");
      break;
    case "PostToolUse":
      markFeed(a, "ok");
      if (s.state === "waiting" && !approvals.some((x) => x.session === a.session)) s.state = "working";
      break;
    case "PostToolUseFailure":
      markFeed(a, "failed");
      flashMood = { mood: "error", until: Date.now() + 1600 };
      break;
    case "PermissionRequest":
      break; // handled by the approval event
    case "Stop":
      s.state = "done";
      s.text = `Done${a.project ? " · " + a.project : ""}`;
      s.sub = a.summary === "Done" ? "" : a.summary;
      s.doneAt = Date.now();
      feed.forEach((r) => r.session === a.session && r.status === "running" && (r.status = "ok"));
      addFeed(a, "");
      chime("done");
      break;
    case "SessionEnd":
      sessions.delete(a.session);
      break;
    default:
      addFeed(a, "");
  }
  render();
}

function onApproval(a) {
  if (approvals.some((x) => x.id === a.id)) return;
  approvals.push(a);
  const s = session(a);
  s.state = "waiting";
  s.text = `Needs you: ${a.summary}`;
  chime("wait");
  openPanel("activity");
  render();
}

function onApprovalClosed(id) {
  const i = approvals.findIndex((x) => x.id === id);
  if (i < 0) return;
  const [a] = approvals.splice(i, 1);
  const s = sessions.get(a.session);
  if (s && s.state === "waiting" && !approvals.some((x) => x.session === a.session)) {
    s.state = "working";
    s.text = a.summary;
  }
  render();
}

async function decide(id, allow, reason) {
  await invoke("resolve_approval", { id, allow, reason: reason || null });
  onApprovalClosed(id);
  if (!keepOpen()) setTimeout(() => !island.matches(":hover") && closePanel(), 400);
}

/* ---------------- rendering ---------------- */

const RANK = { waiting: 4, working: 3, thinking: 3, done: 2, idle: 1 };

function topSession() {
  let best = null;
  for (const s of sessions.values()) {
    if (!best || RANK[s.state] > RANK[best.state] || (RANK[s.state] === RANK[best.state] && s.ts > best.ts)) best = s;
  }
  return best;
}

function render() {
  const now = Date.now();
  const top = topSession();
  const active = [...sessions.values()].filter((s) => s.state === "working" || s.state === "thinking" || s.state === "waiting");
  let state = top ? top.state : "idle";
  if (state === "done" && now - (top.doneAt || 0) > 10000) state = "idle";

  // status text
  let main, sub = "";
  if (toast && toast.until > now) {
    main = toast.text;
  } else if (dragging) {
    main = "Drop me on a window";
    sub = "I'll take a screenshot and you can ask about it";
  } else if (!top) {
    main = hooksConnected ? `${settings.mascot_name} is ready` : "Not connected yet";
    sub = hooksConnected ? "Waiting for Claude Code or Codex" : "Hover here, then Settings → Connect";
  } else {
    main = top.text || `${agentName(top.agent)} · ${top.project}`;
    sub = top.state === "done" ? top.sub : [agentName(top.agent), top.project].filter(Boolean).join(" · ");
    if (top.state === "thinking") sub = top.sub;
  }
  $("status-main").textContent = main;
  $("status-sub").textContent = sub;

  // timer
  $("timer").textContent = top && (top.state === "working" || top.state === "thinking" || top.state === "waiting") ? fmtElapsed(now - top.startedAt) : "";

  // badge
  const badge = $("badge");
  if (approvals.length) {
    badge.hidden = false;
    badge.textContent = approvals.length;
  } else if (active.length > 1) {
    badge.hidden = false;
    badge.textContent = active.length;
    badge.style.background = "var(--cyan)";
  } else badge.hidden = true;
  if (approvals.length) badge.style.background = "";

  // glow + mood
  island.className = `island state-${state}${isOpen ? " open" : ""}${settings.glow && state !== "idle" ? " glow" : ""}`;
  let mood = state;
  if (state === "idle" && now - lastActivityAt > 5 * 60 * 1000) mood = "sleep";
  if (flashMood && flashMood.until > now) mood = flashMood.mood;
  if (dragging) mood = "drag";
  if (askBusy) mood = "thinking";
  robot.set(mood);

  renderApprovals();
  renderFeed();
}

function renderApprovals() {
  const box = $("approvals");
  const ids = approvals.map((a) => a.id).join(",");
  if (box.dataset.ids === ids) return;
  box.dataset.ids = ids;
  box.innerHTML = approvals
    .map(
      (a) => `
    <div class="approval" data-id="${esc(a.id)}">
      <div class="who">${esc(agentName(a.agent))}${a.project ? " · " + esc(a.project) : ""} wants to</div>
      <div class="what">${esc(a.summary)}</div>
      ${a.detail && a.detail !== a.summary ? `<pre>${esc(a.detail)}</pre>` : ""}
      <div class="acts">
        <button class="btn primary" data-act="allow">Allow</button>
        <button class="btn deny" data-act="deny">Deny</button>
        <input placeholder="Optional note for the AI when denying" data-note />
      </div>
    </div>`
    )
    .join("");
  fitWindow();
}

$("approvals").addEventListener("click", (e) => {
  const btn = e.target.closest("button[data-act]");
  if (!btn) return;
  const card = btn.closest(".approval");
  const note = card.querySelector("[data-note]").value.trim();
  decide(card.dataset.id, btn.dataset.act === "allow", note);
});

let feedSig = "";
function renderFeed() {
  const sig = feed.length + ":" + feed.map((r) => r.status).join("") + ":" + Math.floor(Date.now() / 10000);
  if (sig === feedSig) return;
  feedSig = sig;
  $("feed-empty").hidden = feed.length > 0;
  $("feed").innerHTML = feed
    .slice(0, 60)
    .map(
      (r) => `
    <li class="k-${esc(r.kind)} ${esc(r.status)}" title="${esc(r.detail)}">
      <span class="ic">${ICONS[r.kind] || "·"}</span>
      <span class="txt">
        <div class="sum">${esc(r.summary)}</div>
        <div class="meta">${esc(agentName(r.agent))}${r.project ? " · " + esc(r.project) : ""} · ${ago(r.ts)} ago</div>
      </span>
      <span class="st"></span>
    </li>`
    )
    .join("");
  if (isOpen) fitWindow();
}

setInterval(render, 1000);

/* ---------------- drag the robot onto a window ---------------- */

let dragging = false;
let dragStart = null;

robotSlot.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  dragStart = { x: e.clientX, y: e.clientY };
  robotSlot.setPointerCapture(e.pointerId);
});

robotSlot.addEventListener("pointermove", (e) => {
  if (!dragStart) return;
  const dx = e.clientX - dragStart.x;
  const dy = e.clientY - dragStart.y;
  if (!dragging && Math.hypot(dx, dy) > 6) {
    dragging = true;
    robotSlot.classList.add("dragging");
    render();
  }
  if (dragging) {
    robotSlot.style.transition = "none";
    robotSlot.style.transform = `translate(${dx}px, ${dy}px) scale(1.15)`;
  }
});

robotSlot.addEventListener("pointerup", (e) => {
  if (!dragStart) return;
  robotSlot.releasePointerCapture(e.pointerId);
  const wasDragging = dragging;
  const outside = e.clientX < 0 || e.clientY < 0 || e.clientX > window.innerWidth || e.clientY > window.innerHeight;
  dragStart = null;
  dragging = false;
  robotSlot.classList.remove("dragging");
  robotSlot.style.transition = "transform .35s cubic-bezier(.3,1.6,.5,1)";
  robotSlot.style.transform = "";
  if (!wasDragging) {
    // plain click: pin the panel open / closed
    pinned = !pinned;
    $("pin").classList.toggle("on", pinned);
    $("pin").textContent = pinned ? "◆" : "◇";
    pinned ? openPanel() : closePanel();
  } else if (outside) {
    captureNow();
  }
  render();
});

async function captureNow() {
  askBusy = true;
  render();
  try {
    const cap = await invoke("capture_under_cursor");
    chime("snap");
    $("ask-empty").hidden = true;
    $("ask-box").hidden = false;
    $("shot").src = cap.thumb;
    $("shot-title").textContent = [cap.title, cap.app].filter(Boolean).join(" · ") || "Screenshot";
    $("answer").textContent = "";
    $("question").value = "";
    askBusy = false;
    await openPanel("ask");
    await appWindow.setFocus();
    $("question").focus();
  } catch (err) {
    askBusy = false;
    showToast(`Screenshot failed: ${err}`);
    flashMood = { mood: "error", until: Date.now() + 1600 };
  }
  render();
}

$("ask-timer").addEventListener("click", () => {
  let n = 3;
  const tick = () => {
    if (n === 0) return captureNow();
    showToast(`Point at a window… ${n}`, 1100);
    n -= 1;
    setTimeout(tick, 1000);
  };
  closePanel();
  tick();
});

$("ask-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const q = $("question").value.trim();
  if (!q || askBusy) return;
  askBusy = true;
  const ans = $("answer");
  ans.classList.add("loading");
  ans.textContent = `${settings.mascot_name} is looking at the screenshot…`;
  render();
  fitWindow();
  try {
    ans.textContent = await invoke("ask_about_capture", { question: q });
    flashMood = { mood: "done", until: Date.now() + 2500 };
    chime("done");
  } catch (err) {
    ans.textContent = String(err);
    flashMood = { mood: "error", until: Date.now() + 1600 };
  }
  ans.classList.remove("loading");
  askBusy = false;
  render();
  fitWindow();
});

/* ---------------- settings ---------------- */

function showToast(text, ms = 3000) {
  toast = { text, until: Date.now() + ms };
  render();
}

async function refreshHooks() {
  try {
    const st = await invoke("hooks_status");
    hooksConnected = st.claude || st.codex;
    $("hk-claude").textContent = st.claude ? "Connected" : "Not connected";
    $("hk-claude").className = st.claude ? "on-ok" : "muted";
    $("hk-claude").title = st.claude_path;
    $("hk-codex").textContent = st.codex ? "Connected" : "Not connected";
    $("hk-codex").className = st.codex ? "on-ok" : "muted";
    $("hk-codex").title = st.codex_path;
  } catch (err) {
    $("hk-claude").textContent = String(err);
  }
  render();
}

$("hk-install").addEventListener("click", async () => {
  try {
    await invoke("install_hooks");
    showToast("Connected. Restart open Claude Code / Codex sessions.", 5000);
  } catch (err) {
    showToast(String(err), 6000);
  }
  refreshHooks();
});
$("hk-remove").addEventListener("click", async () => {
  try {
    await invoke("uninstall_hooks");
    showToast("Hooks removed");
  } catch (err) {
    showToast(String(err), 6000);
  }
  refreshHooks();
});

function bindSetting(id, key, kind) {
  const el = $(id);
  if (kind === "check") el.checked = !!settings[key];
  else el.value = settings[key];
  el.addEventListener("change", async () => {
    settings[key] = kind === "check" ? el.checked : kind === "num" ? Number(el.value) : el.value;
    await invoke("save_settings", { settings });
    render();
  });
}

$("test-done").addEventListener("click", () => {
  flashMood = { mood: "done", until: Date.now() + 2500 };
  chime("done");
  render();
});
$("test-wait").addEventListener("click", () => {
  flashMood = { mood: "waiting", until: Date.now() + 2500 };
  chime("wait");
  render();
});

/* ---------------- boot ---------------- */

(async () => {
  try {
    settings = { ...settings, ...(await invoke("get_settings")) };
  } catch {}
  bindSetting("s-sound", "sound", "check");
  bindSetting("s-notifications", "notifications", "check");
  bindSetting("s-glow", "glow", "check");
  bindSetting("s-provider", "ask_provider", "text");
  bindSetting("s-timeout", "approval_timeout_secs", "num");

  await listen("ilend://activity", (e) => onActivity(e.payload));
  await listen("ilend://approval", (e) => onApproval(e.payload));
  await listen("ilend://approval-closed", (e) => onApprovalClosed(e.payload));
  await listen("ilend://toast", (e) => {
    showToast(e.payload);
    refreshHooks();
  });
  await listen("ilend://server-error", (e) => showToast(`Hook server failed: ${e.payload}`, 15000));

  await refreshHooks();
  fitWindow();
  render();
})();
