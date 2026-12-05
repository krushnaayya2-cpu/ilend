// Small, soft, original sounds made with Web Audio (no sound files, nothing copyrighted).

export type SoundName = "permission" | "done" | "error" | "pop";

let ctx: AudioContext | undefined;
let enabled = true;
let volume = 0.5;

export function configureSounds(opts: { enabled?: boolean; volume?: number }) {
  if (opts.enabled !== undefined) enabled = opts.enabled;
  if (opts.volume !== undefined) volume = Math.max(0, Math.min(1, opts.volume));
}

/** Notes as [frequency Hz, start s, length s]. */
const TUNES: Record<SoundName, [number, number, number][]> = {
  permission: [[880, 0, 0.12], [1174.7, 0.11, 0.18]],
  done: [[659.3, 0, 0.12], [830.6, 0.09, 0.12], [987.8, 0.18, 0.12], [1318.5, 0.27, 0.32]],
  error: [[392, 0, 0.16], [311.1, 0.15, 0.26]],
  pop: [[1046.5, 0, 0.07]],
};

export function play(name: SoundName) {
  if (!enabled || volume <= 0) return;
  try {
    ctx ??= new AudioContext();
    const now = ctx.currentTime + 0.01;
    const master = ctx.createGain();
    master.gain.value = 0.18 * volume;
    master.connect(ctx.destination);
    for (const [freq, start, len] of TUNES[name]) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = name === "error" ? "triangle" : "sine";
      osc.frequency.value = freq;
      gain.gain.setValueAtTime(0, now + start);
      gain.gain.linearRampToValueAtTime(1, now + start + 0.012);
      gain.gain.exponentialRampToValueAtTime(0.001, now + start + len);
      osc.connect(gain).connect(master);
      osc.start(now + start);
      osc.stop(now + start + len + 0.05);
    }
  } catch {
    // no audio device: stay quiet
  }
}
