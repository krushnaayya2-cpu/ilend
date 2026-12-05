// Bit: AgentBar's robot. An SVG face whose eyes blink, look around, follow the
// cursor and change with Bit's mood. Animations use CSS transforms (cheap to draw)
// and run only while needed.

import type { Mood } from "./mapping";

export const MOODS: Mood[] = [
  "idle", "thinking", "reading", "editing", "running", "browsing", "helper", "waiting", "done", "error", "denied",
];

/** Short labels for the preview page. */
export const MOOD_LABELS: Record<Mood, string> = {
  idle: "Idle", thinking: "Thinking", reading: "Reading / searching", editing: "Editing", running: "Running a command",
  browsing: "Browsing", helper: "With a helper", waiting: "Needs you", done: "Done", error: "Error", denied: "Denied",
};

const LINES = ["Still on it!", "Want me to nap?", "Beep boop.", "All systems go!", "I like your code.", "Coffee break?",
  "Watching closely 👀", "Need anything?"];

const SVG = `
<svg class="bit" viewBox="0 0 48 48" aria-hidden="true">
  <defs>
    <linearGradient id="bit-metal" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="var(--bit-head-top)"/>
      <stop offset="1" stop-color="var(--bit-head-bottom)"/>
    </linearGradient>
    <radialGradient id="bit-screen" cx="0.5" cy="0.35" r="0.8">
      <stop offset="0" stop-color="#1b2338"/>
      <stop offset="1" stop-color="#0a0e19"/>
    </radialGradient>
  </defs>
  <g class="bit-body">
    <g class="bit-antenna">
      <line x1="24" y1="9.5" x2="24" y2="4.8" stroke="var(--bit-head-bottom)" stroke-width="1.6" stroke-linecap="round"/>
      <circle class="bit-spin" cx="24" cy="3.4" r="3.6" fill="none" stroke="var(--c)" stroke-width="0.9"
              stroke-dasharray="5 4.4" stroke-linecap="round"/>
      <circle class="bit-light" cx="24" cy="3.4" r="2.1" fill="var(--c)"/>
      <circle class="bit-sparkle" cx="24" cy="-1" r="0.8" fill="#fff"/>
    </g>
    <rect class="bit-ear" x="2.6" y="20" width="4" height="10" rx="2" fill="var(--c)"/>
    <rect class="bit-ear" x="41.4" y="20" width="4" height="10" rx="2" fill="var(--c)"/>
    <rect class="bit-head" x="5.5" y="9" width="37" height="32" rx="11.5" fill="url(#bit-metal)"/>
    <rect class="bit-screen" x="9.5" y="13.5" width="29" height="22" rx="8" fill="url(#bit-screen)"/>
    <g class="bit-face">
      <g class="bit-eyes">
        <g class="bit-scan">
          ${[18, 30].map((x) => `
          <g transform="translate(${x} 23.6)">
            <g class="bit-eye">
              <g class="bit-lid">
                <rect class="bit-pupil" x="-3" y="-4.2" width="6" height="8.4" rx="3" fill="var(--c)"/>
                <circle class="bit-shine" cx="-1.1" cy="-2.1" r="1.05" fill="#fff"/>
              </g>
              <path class="bit-happy" d="M-3.4 1.4 Q0 -3.6 3.4 1.4" fill="none" stroke="var(--c)" stroke-width="2"
                    stroke-linecap="round"/>
              <g class="bit-x" stroke="var(--c)" stroke-width="1.9" stroke-linecap="round">
                <line x1="-2.6" y1="-2.6" x2="2.6" y2="2.6"/><line x1="2.6" y1="-2.6" x2="-2.6" y2="2.6"/>
              </g>
            </g>
          </g>`).join("")}
        </g>
      </g>
      <circle class="bit-cheek" cx="13.2" cy="29.6" r="1.8"/>
      <circle class="bit-cheek" cx="34.8" cy="29.6" r="1.8"/>
      <path class="bit-mouth" d="M21.2 30.4 Q24 32.6 26.8 30.4" fill="none" stroke="var(--c)" stroke-width="1.3"
            stroke-linecap="round"/>
    </g>
  </g>
  <text class="bit-z" x="38" y="10">z</text>
</svg>`;

const reducedMotion = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

export class Bit {
  readonly el: HTMLElement;
  private svg: SVGSVGElement;
  private mood: Mood = "idle";
  private blinkTimer = 0;
  private glanceTimer = 0;
  private sleepTimer = 0;
  private moodTimer = 0;
  private hovering = false;
  private stopped = false;

  constructor(host: HTMLElement, opts: { size?: number; interactive?: boolean } = {}) {
    this.el = document.createElement("div");
    this.el.className = "bit-wrap";
    if (opts.size) this.el.style.setProperty("--bit-size", `${opts.size}px`);
    this.el.innerHTML = SVG;
    host.appendChild(this.el);
    this.svg = this.el.querySelector("svg")!;
    this.setMood("idle");
    if (reducedMotion()) this.el.classList.add("calm");
    this.scheduleBlink();
    this.scheduleGlance();
    if (opts.interactive !== false) {
      this.el.addEventListener("mouseenter", () => this.hover(true));
      this.el.addEventListener("mouseleave", () => this.hover(false));
    }
    document.addEventListener("visibilitychange", () => this.el.classList.toggle("paused", document.hidden));
  }

  get current(): Mood {
    return this.mood;
  }

  setMood(mood: Mood) {
    if (mood === this.mood && this.svg.classList.contains(`mood-${mood}`)) return;
    const before = this.mood;
    this.mood = mood;
    for (const m of MOODS) this.svg.classList.toggle(`mood-${m}`, m === mood);
    this.el.dataset.mood = mood;
    window.clearTimeout(this.sleepTimer);
    window.clearTimeout(this.moodTimer);
    this.svg.classList.remove("sleepy");
    if (mood === "idle") this.sleepTimer = window.setTimeout(() => this.svg.classList.add("sleepy"), 2 * 60 * 1000);
    if (before !== mood) this.dilate();
    // One-off moves when a mood starts.
    if (mood === "done") { this.play("hop"); this.confetti(); }
    if (mood === "error") this.play("shake");
    if (mood === "waiting") this.play("wiggle");
    if (mood === "denied") { this.blink(260); this.play("nod"); }
  }

  /** Look towards a point on screen (client coordinates); null = look ahead. */
  lookAt(x: number | null, y?: number) {
    if (x === null || y === undefined) {
      this.setGaze(0, 0);
      return;
    }
    const r = this.el.getBoundingClientRect();
    const dx = x - (r.left + r.width / 2);
    const dy = y - (r.top + r.height / 2);
    const d = Math.hypot(dx, dy) || 1;
    const reach = Math.min(1, d / 160);
    this.setGaze((dx / d) * 2.4 * reach, (dy / d) * 1.8 * reach);
  }

  /** Little reactions to what you do. */
  react(kind: "click" | "allow" | "deny" | "poke"): string | undefined {
    if (kind === "click") this.play("bounce");
    if (kind === "allow") { this.blink(180); this.flash("happy"); }
    if (kind === "deny") this.play("nod");
    if (kind === "poke") {
      this.play("bounce");
      this.flash("happy");
      return LINES[Math.floor(Math.random() * LINES.length)];
    }
    return undefined;
  }

  blink(duration = 150) {
    if (this.stopped) return;
    for (const lid of this.svg.querySelectorAll<SVGGElement>(".bit-lid")) {
      lid.animate(
        [{ transform: "scaleY(1)" }, { transform: "scaleY(0.08)", offset: 0.45 }, { transform: "scaleY(1)" }],
        { duration, easing: "ease-in-out", composite: "add" },
      );
    }
  }

  destroy() {
    this.stopped = true;
    window.clearTimeout(this.blinkTimer);
    window.clearTimeout(this.glanceTimer);
    window.clearTimeout(this.sleepTimer);
    window.clearTimeout(this.moodTimer);
    this.el.remove();
  }

  // --- internals -----------------------------------------------------------------

  private setGaze(gx: number, gy: number) {
    this.svg.style.setProperty("--gx", `${gx.toFixed(2)}px`);
    this.svg.style.setProperty("--gy", `${gy.toFixed(2)}px`);
  }

  private hover(on: boolean) {
    this.hovering = on;
    this.svg.classList.toggle("hover", on);
    if (!on) this.lookAt(null);
  }

  private scheduleBlink() {
    const next = 2000 + Math.random() * 4000;
    this.blinkTimer = window.setTimeout(() => {
      if (document.hidden || this.stopped) return this.scheduleBlink();
      const slow = this.mood === "idle";
      this.blink(slow ? 260 : 150);
      if (Math.random() < 0.22) window.setTimeout(() => this.blink(130), 230); // double blink
      this.scheduleBlink();
    }, next);
  }

  private scheduleGlance() {
    this.glanceTimer = window.setTimeout(() => {
      if (!document.hidden && !this.stopped && !this.hovering && ["idle", "done", "editing", "helper"].includes(this.mood)) {
        const gx = (Math.random() * 2 - 1) * 2.2;
        const gy = (Math.random() * 2 - 1) * 1.2;
        this.setGaze(gx, gy);
        window.setTimeout(() => !this.hovering && this.setGaze(0, 0), 700 + Math.random() * 900);
      }
      this.scheduleGlance();
    }, 3500 + Math.random() * 5000);
  }

  private dilate() {
    for (const p of this.svg.querySelectorAll<SVGRectElement>(".bit-pupil")) {
      p.animate([{ transform: "scale(1)" }, { transform: "scale(1.18)" }, { transform: "scale(1)" }],
        { duration: 420, easing: "cubic-bezier(.34,1.56,.64,1)", composite: "add" });
    }
  }

  private play(name: "hop" | "shake" | "wiggle" | "nod" | "bounce") {
    if (this.el.classList.contains("calm")) return;
    const body = this.svg.querySelector<SVGGElement>(".bit-body")!;
    const frames: Record<typeof name, Keyframe[]> = {
      hop: [{ transform: "translateY(0)" }, { transform: "translateY(-5px)", offset: 0.35 },
        { transform: "translateY(0)", offset: 0.7 }, { transform: "translateY(-1.5px)", offset: 0.85 }, { transform: "translateY(0)" }],
      shake: [{ transform: "rotate(0)" }, { transform: "rotate(-9deg)" }, { transform: "rotate(8deg)" },
        { transform: "rotate(-5deg)" }, { transform: "rotate(3deg)" }, { transform: "rotate(0)" }],
      wiggle: [{ transform: "rotate(0)" }, { transform: "rotate(-8deg)" }, { transform: "rotate(6deg)" },
        { transform: "rotate(-3deg)" }, { transform: "rotate(0)" }],
      nod: [{ transform: "translateY(0)" }, { transform: "translateY(2.5px)" }, { transform: "translateY(0)" }],
      bounce: [{ transform: "scale(1)" }, { transform: "scale(0.88, 1.08)", offset: 0.3 },
        { transform: "scale(1.06, 0.95)", offset: 0.6 }, { transform: "scale(1)" }],
    };
    body.animate(frames[name], {
      duration: name === "hop" ? 620 : name === "shake" ? 520 : 460,
      easing: "cubic-bezier(.34,1.3,.64,1)", composite: "add",
    });
  }

  private flash(cls: string) {
    this.svg.classList.add(cls);
    window.setTimeout(() => this.svg.classList.remove(cls), 900);
  }

  private confetti() {
    if (this.el.classList.contains("calm")) return;
    const colors = ["#7ee8a2", "#ffd166", "#8fb6ff", "#ff9fc8", "#c3a6ff"];
    for (let i = 0; i < 14; i++) {
      const p = document.createElement("i");
      p.className = "bit-confetti";
      p.style.background = colors[i % colors.length];
      this.el.appendChild(p);
      const angle = (Math.PI * 2 * i) / 14 + Math.random() * 0.4;
      const dist = 16 + Math.random() * 18;
      const anim = p.animate(
        [
          { transform: "translate(-50%, -50%) scale(1) rotate(0)", opacity: 1 },
          { transform: `translate(calc(-50% + ${Math.cos(angle) * dist}px), calc(-50% + ${Math.sin(angle) * dist - 6}px)) scale(.6) rotate(${Math.random() * 360}deg)`, opacity: 0 },
        ],
        { duration: 750 + Math.random() * 300, easing: "cubic-bezier(.2,.7,.3,1)" },
      );
      anim.onfinish = () => p.remove();
    }
  }
}
