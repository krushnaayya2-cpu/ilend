import { Bit, MOODS, MOOD_LABELS } from "./bit";
import { FakeBridge } from "./bridge";
import { demoScript, DEMO_STEPS } from "./demo";
import { mountIsland } from "./island";

const grid = document.getElementById("grid")!;
for (const mood of MOODS) {
  const card = document.createElement("div");
  card.className = "card";
  grid.appendChild(card);
  const bit = new Bit(card, { size: 96 });
  bit.setMood(mood);
  card.insertAdjacentHTML("beforeend", `<span>${MOOD_LABELS[mood]}</span>`);
  card.addEventListener("click", () => bit.react("click"));
  card.addEventListener("dblclick", () => bit.react("poke"));
  card.addEventListener("mousemove", (e) => bit.lookAt(e.clientX, e.clientY));
  card.addEventListener("mouseleave", () => bit.lookAt(null));
  // replay the one-off moves now and then so they can be seen
  if (["done", "error", "waiting", "denied"].includes(mood)) {
    setInterval(() => { bit.setMood("idle"); setTimeout(() => bit.setMood(mood), 60); }, 4000 + Math.random() * 1500);
  }
}

const fake = new FakeBridge();
const island = mountIsland(document.getElementById("island-host")!, fake, { pinned: true });
const controls = document.getElementById("controls")!;
const add = (label: string, fn: () => void) => {
  const b = document.createElement("button");
  b.textContent = label;
  b.onclick = fn;
  controls.appendChild(b);
};
let n = 0;
add("▶ Play demo session", () => demoScript(fake, false));
for (const [, ev] of DEMO_STEPS) {
  if (ev.hook_event_name === "PostToolUse") continue;
  const label = ev.hook_event_name === "PreToolUse" ? `${ev.tool_name}` : ev.hook_event_name;
  add(label, () => fake.emit(ev.hook_event_name === "PermissionRequest" ? { ...ev, request_id: `p${++n}` } : ev));
}
add("Error", () => fake.emit({ hook_event_name: "PostToolUseFailure", session_id: "demo", tool_name: "Bash", tool_input: { command: "npm test" } }));
add("Second session", () => fake.emit({ hook_event_name: "PreToolUse", session_id: "api", cwd: "/code/api", tool_name: "Grep", tool_input: {} }));
add("Collapse / expand", () => island.setExpanded(!document.querySelector(".island")!.classList.contains("expanded")));
(window as unknown as { agentbar: unknown }).agentbar = { fake, island };
