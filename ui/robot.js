// Pip, Ilend's robot. Original design: cream TV-head, dark visor, mint
// pill eyes, coral ear dials and a mood-coloured antenna bulb.
// Moods: idle, thinking, working, waiting, done, error, sleep, drag.

const ROBOT_SVG = `
<svg class="robot mood-idle" viewBox="0 0 100 100" aria-hidden="true">
  <g class="rb-body">
    <g class="rb-antenna">
      <line x1="50" y1="25" x2="50" y2="13" stroke="#282c3e" stroke-width="3.4" stroke-linecap="round"/>
      <circle class="rb-orb" cx="50" cy="11" r="6.2"/>
      <circle class="rb-orb-ring" cx="50" cy="11" r="6.2"/>
    </g>
    <rect class="rb-ear" x="9" y="43" width="10" height="22" rx="4.5"/>
    <rect class="rb-ear" x="81" y="43" width="10" height="22" rx="4.5"/>
    <rect class="rb-head" x="16" y="24" width="68" height="62" rx="21"/>
    <rect class="rb-visor" x="24" y="36" width="52" height="34" rx="15"/>
    <g class="rb-eyes">
      <g class="eyes eyes-normal">
        <rect class="eye eye-l" x="35" y="44.5" width="9" height="15" rx="4.5"/>
        <rect class="eye eye-r" x="56" y="44.5" width="9" height="15" rx="4.5"/>
      </g>
      <g class="eyes eyes-happy" fill="none" stroke-width="3.6" stroke-linecap="round">
        <path d="M34 55 Q39.5 46 45 55"/>
        <path d="M55 55 Q60.5 46 66 55"/>
      </g>
      <g class="eyes eyes-x" stroke-width="3.4" stroke-linecap="round">
        <path d="M35 47 L44 57 M44 47 L35 57"/>
        <path d="M56 47 L65 57 M65 47 L56 57"/>
      </g>
      <g class="eyes eyes-sleep" stroke-width="3.4" stroke-linecap="round">
        <path d="M34 53 L45 53"/>
        <path d="M55 53 L66 53"/>
      </g>
      <g class="eyes eyes-ask">
        <rect class="eye" x="35" y="47" width="9" height="11" rx="4.5"/>
        <rect class="eye" x="56" y="42" width="9" height="17" rx="4.5"/>
      </g>
    </g>
    <circle class="rb-cheek" cx="29" cy="77" r="2.6"/>
    <circle class="rb-cheek" cx="71" cy="77" r="2.6"/>
  </g>
  <g class="rb-zz">
    <text x="78" y="22">z</text>
    <text x="86" y="12">z</text>
  </g>
</svg>`;

export function mountRobot(el) {
  el.innerHTML = ROBOT_SVG;
  const svg = el.querySelector("svg");
  let mood = "idle";
  return {
    get mood() {
      return mood;
    },
    set(next) {
      if (next === mood) return;
      svg.classList.remove(`mood-${mood}`);
      mood = next;
      svg.classList.add(`mood-${mood}`);
    },
  };
}
