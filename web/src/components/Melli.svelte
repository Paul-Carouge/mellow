<script lang="ts">
  import { untrack } from "svelte";

  import { isPictureAnimationWanted } from "../lib/motion.svelte";
  import type { MelliState } from "./melli";
  import { watchWhetherOutOfSight } from "./melli-rest";
  import { areMessagesScrolling } from "./message-scrolling.svelte";

  // Melli, the Mellow mascot and logo (DESIGN.md §2.10). One named part per element: a state only
  // shows, hides or restyles parts, so adding one is a few CSS rules. `motion` parts loop; poses
  // and colours ease between states. Decorative: the host names what Melli stands for. Melli has
  // no tile: it sits on the host's surface, and a host on apricot sets `--melli-mark` to ink.
  interface Props {
    state?: MelliState;
    /** A `--mw-*` length token, for example "--mw-component-rail-item-size". */
    sizeToken: string;
    /** The still pose of the state even when motion is allowed (the gallery); reduced motion gets it unless the reader chose "Always animate". */
    isStill?: boolean;
    /**
     * Something for the reader arrived: each increase plays the chime once (a hop and a swinging
     * bell). An increase during a chime does not restart it; a still Melli never chimes.
     */
    chime?: number;
    /**
     * The rail's Melli: its loops pause where they are while nobody can see it or the messages
     * scroll (`melli-rest.ts`), and resume from there.
     */
    restsWhenUnseen?: boolean;
  }

  // Renamed: a binding called `state` would shadow the `$state` rune.
  let { state: shownState = "idle", sizeToken, isStill = false, chime = 0, restsWhenUnseen = false }: Props = $props();

  let isOutOfSight = $state(false);
  const isResting = $derived(restsWhenUnseen && (isOutOfSight || areMessagesScrolling()));

  const isStillPose = $derived(isStill || !isPictureAnimationWanted(true));
  let isChiming = $state(false);
  // Plain: only an increase after mounting plays, never the count Melli was created with.
  let chimesSeen = untrack(() => chime);
  $effect(() => {
    if (chime > chimesSeen) {
      chimesSeen = chime;
      if (!untrack(() => isStillPose)) {
        isChiming = true;
      }
    }
  });

  // The cloud: a core and six puffs. The outline is the same circles grown by OUTLINE_WIDTH and
  // drawn behind, so only the cloud's outer edge shows.
  const PUFF_CIRCLES = [
    { cx: 128, cy: 124, r: 62 },
    { cx: 128, cy: 78, r: 30 },
    { cx: 167.8, cy: 101, r: 30 },
    { cx: 167.8, cy: 147, r: 30 },
    { cx: 128, cy: 170, r: 30 },
    { cx: 88.2, cy: 147, r: 30 },
    { cx: 88.2, cy: 101, r: 30 },
  ];
  const OUTLINE_WIDTH = 6;
</script>

<svg
  class={["melli", isStillPose && "is-still", isChiming && !isStillPose && "is-chiming", isResting && "is-resting"]}
  {@attach restsWhenUnseen && ((picture: SVGSVGElement) => watchWhetherOutOfSight(picture, (isHidden) => (isOutOfSight = isHidden)))}
  data-state={shownState}
  viewBox="0 0 256 256"
  aria-hidden="true"
  focusable="false"
  style:width="var({sizeToken})"
  style:height="var({sizeToken})"
  onanimationend={(event) => {
    // Scoped keyframe names carry a prefix; the hop is the chime's longest part.
    if (event.animationName.endsWith("chime-hop")) {
      isChiming = false;
    }
  }}
>
  <ellipse class="shadow" cx="128" cy="222" rx="54" ry="7" />
  <!-- Behind the cloud, so each drop falls out of it. -->
  <g class="mark drops">
    <path class="drop" d="M104 194C108 200 111 204 111 207A7 7 0 0 1 97 207C97 204 100 200 104 194Z" />
    <path class="drop" d="M128 194C132 200 135 204 135 207A7 7 0 0 1 121 207C121 204 124 200 128 194Z" />
    <path class="drop" d="M152 194C156 200 159 204 159 207A7 7 0 0 1 145 207C145 204 148 200 152 194Z" />
  </g>
  <!-- Ripples where each drop lands. -->
  <g class="mark splashes">
    <ellipse class="splash" cx="104" cy="222" rx="12" ry="3.5" />
    <ellipse class="splash" cx="128" cy="222" rx="12" ry="3.5" />
    <ellipse class="splash" cx="152" cy="222" rx="12" ry="3.5" />
  </g>
  <!-- The host's pointer (a hovered or pressed button) wraps the chime's hop, which wraps the
       state's own loop, so all play together. -->
  <g class="react">
  <g class="chime-hop">
  <g class="motion">
    <g class="puff">
      <g class="cloud-outline">
        {#each PUFF_CIRCLES as circle, index (index)}
          <circle cx={circle.cx} cy={circle.cy} r={circle.r + OUTLINE_WIDTH} />
        {/each}
      </g>
      <g class="cloud-body">
        {#each PUFF_CIRCLES as circle, index (index)}
          <circle cx={circle.cx} cy={circle.cy} r={circle.r} />
        {/each}
      </g>
    </g>
    <g class="face">
      <!-- Where the eyes look: now and then around, at the dots while connecting. -->
      <g class="look">
      <g class="blush">
        <ellipse cx="100" cy="144" rx="10" ry="6" />
        <ellipse cx="156" cy="144" rx="10" ry="6" />
      </g>
      <g class="eyes">
        <g class="eyes-blink">
          <rect x="110" y="112" width="12" height="24" rx="6" />
          <rect x="134" y="112" width="12" height="24" rx="6" />
          <circle class="glint" cx="118" cy="118" r="3" />
          <circle class="glint" cx="142" cy="118" r="3" />
        </g>
      </g>
      <g class="stroke eyes-happy">
        <path d="M109 129Q116 114 123 129" />
        <path d="M133 129Q140 114 147 129" />
      </g>
      <g class="stroke eyes-closed">
        <path d="M109 124Q116 132 123 124" />
        <path d="M133 124Q140 132 147 124" />
      </g>
      <ellipse class="mouth" cx="128" cy="150" rx="6" ry="5" />
      </g>
    </g>
  </g>
  </g>
  </g>
  <g class="mark dots">
    <circle class="dot" cx="156" cy="44" r="8" />
    <circle class="dot" cx="180" cy="44" r="8" />
    <circle class="dot" cx="204" cy="44" r="8" />
  </g>
  <g class="mark sparkle">
    <path class="star" d="M194 36Q197 55 216 58Q197 61 194 80Q191 61 172 58Q191 55 194 36Z" />
    <path class="star star-small" d="M58 34Q59.5 42.5 68 44Q59.5 45.5 58 54Q56.5 45.5 48 44Q56.5 42.5 58 34Z" />
  </g>
  <g class="stroke mark rings">
    <path d="M46 100Q34 124 46 148" />
    <path d="M30 88Q14 124 30 160" />
    <path d="M210 100Q222 124 210 148" />
    <path d="M226 88Q242 124 226 160" />
  </g>
  <g class="stroke mark waves">
    <path class="wave" d="M210 106Q221 124 210 142" />
    <path class="wave" d="M226 94Q241 124 226 154" />
  </g>
  <g class="stroke mark arrow">
    <path d="M200 84V44M186 58L200 44L214 58" />
  </g>
  <!-- A small bell where the big sparkle sits: it swings in the chime and is crossed out in
       Do not disturb. -->
  <g class="mark bell">
    <path d="M176 76V62A16 16 0 0 1 208 62V76L214 82H170Z" />
    <circle cx="192" cy="88" r="6" />
  </g>
  <g class="stroke mark bell-slash">
    <path d="M168 44L216 92" />
  </g>
  <!-- Three sparks bursting around the bell in the chime. -->
  <g class="mark chime-sparks">
    <path class="spark" d="M166 40Q167.5 46.5 174 48Q167.5 49.5 166 56Q164.5 49.5 158 48Q164.5 46.5 166 40Z" />
    <path class="spark" d="M222 52Q223.5 58.5 230 60Q223.5 61.5 222 68Q220.5 61.5 214 60Q220.5 58.5 222 52Z" />
    <path class="spark" d="M216 88Q217.5 94.5 224 96Q217.5 97.5 216 104Q214.5 97.5 208 96Q214.5 94.5 216 88Z" />
  </g>
  <g class="stroke mark zzz">
    <path class="z" d="M164 58H180L164 74H180" />
    <path class="z z-small" d="M188 34H200L188 46H200" />
  </g>
</svg>

<style>
  /* Melli, juicier (owner 2026-12-08): squash and stretch on every landing, puffs that wobble like
     jelly, eyes that look around, marks that pop with overshoot and settle. Amplitudes in viewBox
     units. */
  .melli {
    --mark: var(--melli-mark, var(--mw-color-mascot-mark));
    --change: var(--mw-component-melli-state-change-duration) var(--mw-component-melli-state-change-easing);
    --spring: cubic-bezier(0.34, 1.56, 0.64, 1);
    display: block;
    flex-shrink: 0;
    overflow: visible;
  }
  .shadow,
  .eyes,
  .eyes-blink,
  .mouth,
  .mark,
  .mark > *,
  .blush > *,
  .cloud-outline > *,
  .cloud-body > * {
    transform-box: fill-box;
    transform-origin: center;
  }

  /* Parts */
  .shadow {
    fill: var(--mw-color-mascot-shadow);
    animation: shadow-float var(--mw-component-melli-float-duration) ease-in-out infinite;
  }
  .react,
  .chime-hop,
  .motion {
    transform-box: view-box;
    transform-origin: 128px 200px;
  }
  .motion {
    animation: float var(--mw-component-melli-float-duration) ease-in-out infinite;
  }
  .react {
    transition: transform 420ms var(--spring);
  }
  .cloud-outline {
    fill: var(--mw-color-mascot-outline);
  }
  .cloud-body {
    fill: var(--mw-color-mascot-body);
    transition: fill var(--change);
  }
  /* Each puff wobbles on its own beat, outline and body together: soft jelly. */
  :is(.cloud-outline, .cloud-body) > :nth-child(n + 2) {
    animation: jelly 2400ms ease-in-out infinite;
  }
  :is(.cloud-outline, .cloud-body) > :nth-child(3) { animation-delay: -400ms; }
  :is(.cloud-outline, .cloud-body) > :nth-child(4) { animation-delay: -800ms; }
  :is(.cloud-outline, .cloud-body) > :nth-child(5) { animation-delay: -1200ms; }
  :is(.cloud-outline, .cloud-body) > :nth-child(6) { animation-delay: -1600ms; }
  :is(.cloud-outline, .cloud-body) > :nth-child(7) { animation-delay: -2000ms; }
  .puff {
    transform-box: view-box;
    transform-origin: 128px 124px;
    animation: spin var(--mw-component-melli-puff-spin-duration) linear infinite;
  }
  .face {
    transition: transform var(--change);
  }
  .look {
    animation: glance 9000ms ease-in-out infinite;
  }
  .eyes {
    fill: var(--mw-color-mascot-ink);
    transform-origin: center bottom;
    transition:
      transform 260ms var(--spring),
      opacity var(--change);
  }
  .eyes-blink {
    animation: blink var(--mw-component-melli-blink-duration) infinite;
  }
  .glint {
    fill: var(--mw-color-mascot-body);
    opacity: 0;
    transition: opacity var(--change);
  }
  .blush {
    fill: var(--mw-color-mascot-blush);
  }
  .stroke {
    fill: none;
    stroke: var(--mw-color-mascot-ink);
    stroke-width: 8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .mouth {
    fill: var(--mw-color-mascot-ink);
  }
  .dots,
  .sparkle,
  .drops,
  .bell,
  .chime-sparks {
    fill: var(--mark);
  }
  .bell,
  .bell > * {
    transform-origin: 50% 0;
  }
  .stroke.mark {
    stroke: var(--mark);
  }
  .splashes {
    fill: none;
    stroke: var(--mark);
    stroke-width: 4;
  }
  .blush,
  .eyes-happy,
  .eyes-closed,
  .mouth,
  .mark {
    opacity: 0;
    transition: opacity var(--change);
  }

  /* In a hovered button (Home): a quick squash, a pop up, a bright look; pressed: squashed flat. */
  :global(button:hover) .react {
    transform: translateY(-5px) scale(0.98, 1.03);
    animation: hover-pop 460ms ease-out;
  }
  :global(button:hover) .eyes {
    transform: scaleY(1.14);
  }
  :global(button:active) .react {
    transform: translateY(1px) scale(1.09, 0.9);
    transition-duration: 90ms;
    animation: none;
  }

  /* connecting: the eyes follow each dot as it pops up. */
  [data-state="connecting"] .face {
    transform: translate(1px, -5px);
  }
  [data-state="connecting"] .look {
    animation: track var(--mw-component-melli-wait-duration) ease-in-out infinite;
  }
  [data-state="connecting"] .dots {
    opacity: 1;
  }
  [data-state="connecting"] .dot {
    animation: wait var(--mw-component-melli-wait-duration) ease-in-out infinite;
  }
  [data-state="connecting"] .dot:nth-child(2) {
    animation-delay: calc(var(--mw-component-melli-wait-duration) / 6);
  }
  [data-state="connecting"] .dot:nth-child(3) {
    animation-delay: calc(var(--mw-component-melli-wait-duration) / 3);
  }

  /* connection-lost: grey and heavy, a shiver now and then, drops that stretch and splash. */
  [data-state="connection-lost"] .puff,
  [data-state="connection-lost"] :is(.cloud-outline, .cloud-body) > * {
    animation-play-state: paused;
  }
  [data-state="connection-lost"] .cloud-body {
    fill: var(--mw-color-mascot-body-overcast);
  }
  [data-state="connection-lost"] .eyes {
    transform: scaleY(0.45);
  }
  [data-state="connection-lost"] .look {
    animation: none;
    transform: translateY(3px);
  }
  [data-state="connection-lost"] .motion {
    animation: sag calc(var(--mw-component-melli-rain-duration) * 2) ease-in-out infinite;
  }
  [data-state="connection-lost"] .shadow {
    animation: none;
    transform: scaleX(1.06);
  }
  [data-state="connection-lost"] :is(.drops, .splashes) {
    opacity: 1;
  }
  [data-state="connection-lost"] .drop {
    animation: rain var(--mw-component-melli-rain-duration) ease-in infinite;
  }
  [data-state="connection-lost"] .splash {
    animation: splash var(--mw-component-melli-rain-duration) ease-out infinite;
  }
  [data-state="connection-lost"] :is(.drop, .splash):nth-child(2) {
    animation-delay: calc(var(--mw-component-melli-rain-duration) / -3);
  }
  [data-state="connection-lost"] :is(.drop, .splash):nth-child(3) {
    animation-delay: calc(var(--mw-component-melli-rain-duration) / -1.5);
  }

  /* notification: happy eyes and blush, a happy double hop, sparkles that pop and spin. */
  [data-state="notification"] .eyes {
    opacity: 0;
  }
  [data-state="notification"] :is(.eyes-happy, .blush, .sparkle) {
    opacity: 1;
  }
  [data-state="notification"] .motion {
    animation: happy-hop var(--mw-component-melli-hop-duration) ease-in-out infinite;
  }
  [data-state="notification"] .shadow {
    animation: shadow-hop var(--mw-component-melli-hop-duration) ease-in-out infinite;
  }
  [data-state="notification"] .blush > * {
    animation: blush-pulse var(--mw-component-melli-hop-duration) ease-in-out infinite;
  }
  [data-state="notification"] .star {
    animation: twinkle var(--mw-component-melli-hop-duration) ease-out infinite;
  }
  [data-state="notification"] .star-small {
    animation-delay: calc(var(--mw-component-melli-hop-duration) / -2);
  }

  /* do-not-disturb: eyes closed, a deep slow breath with a sleepy lean, the bell dozing. */
  [data-state="do-not-disturb"] .eyes {
    opacity: 0;
  }
  [data-state="do-not-disturb"] :is(.eyes-closed, .bell, .bell-slash) {
    opacity: 1;
  }
  [data-state="do-not-disturb"] :is(.puff, .look),
  [data-state="do-not-disturb"] :is(.cloud-outline, .cloud-body) > * {
    animation-play-state: paused;
  }
  [data-state="do-not-disturb"] .motion {
    animation: breathe var(--mw-component-melli-sleep-duration) ease-in-out infinite;
  }
  [data-state="do-not-disturb"] .shadow {
    animation: shadow-breathe var(--mw-component-melli-sleep-duration) ease-in-out infinite;
  }
  [data-state="do-not-disturb"] .bell {
    animation: doze var(--mw-component-melli-sleep-duration) ease-in-out infinite;
  }

  /* The chime, over any state: crouch, launch, hang, land with a squash, a little rebound; the
     bell pops in and swings, three sparks burst around it. */
  .is-chiming .chime-hop {
    animation: chime-hop var(--mw-component-melli-chime-duration) linear;
  }
  .is-chiming .shadow {
    animation: shadow-chime var(--mw-component-melli-chime-duration) linear;
  }
  .is-chiming :is(.eyes, .sparkle) {
    opacity: 0;
  }
  .is-chiming :is(.eyes-happy, .blush, .chime-sparks) {
    opacity: 1;
  }
  .is-chiming .bell {
    opacity: 1;
    animation: bell-swing var(--mw-component-melli-chime-duration) ease-in-out;
  }
  .is-chiming .spark {
    animation: spark var(--mw-component-melli-chime-duration) ease-out both;
  }
  .is-chiming .spark:nth-child(2) { animation-delay: 60ms; }
  .is-chiming .spark:nth-child(3) { animation-delay: 120ms; }

  /* incoming-call: wide eyes, rocking bursts with a hop, rings rippling outwards. */
  [data-state="incoming-call"] .eyes {
    transform: scaleY(1.18);
  }
  [data-state="incoming-call"] .rings {
    opacity: 1;
  }
  [data-state="incoming-call"] .rings > * {
    animation: ripple-left var(--mw-component-melli-ring-duration) ease-out infinite;
  }
  [data-state="incoming-call"] .rings > :nth-child(n + 3) {
    animation-name: ripple-right;
  }
  [data-state="incoming-call"] .rings > :nth-child(2n) {
    animation-delay: 120ms;
  }
  [data-state="incoming-call"] .motion {
    animation: ring var(--mw-component-melli-ring-duration) ease-in-out infinite;
  }
  [data-state="incoming-call"] .shadow {
    animation: shadow-ring var(--mw-component-melli-ring-duration) ease-in-out infinite;
  }

  /* in-call: a bouncy bob in time with the talk, waves rolling out. */
  [data-state="in-call"] :is(.mouth, .waves) {
    opacity: 1;
  }
  [data-state="in-call"] .motion {
    animation: bob var(--mw-component-melli-talk-duration) ease-in-out infinite;
  }
  [data-state="in-call"] .shadow {
    animation: shadow-bob var(--mw-component-melli-talk-duration) ease-in-out infinite;
  }
  [data-state="in-call"] .mouth {
    animation: talk calc(var(--mw-component-melli-talk-duration) / 2) ease-in-out infinite;
  }
  [data-state="in-call"] .wave {
    animation: wave var(--mw-component-melli-talk-duration) ease-out infinite;
  }
  [data-state="in-call"] .wave:nth-child(2) {
    animation-delay: calc(var(--mw-component-melli-talk-duration) / 6);
  }

  /* update-available: sparkly eyes, a crouch-and-spring double bounce, the arrow shooting up. */
  [data-state="update-available"] :is(.glint, .blush, .arrow) {
    opacity: 1;
  }
  [data-state="update-available"] .motion {
    animation: bounce var(--mw-component-melli-excited-duration) linear infinite;
  }
  [data-state="update-available"] .shadow {
    animation: shadow-bounce var(--mw-component-melli-excited-duration) linear infinite;
  }
  [data-state="update-available"] .arrow {
    animation: rise var(--mw-component-melli-excited-duration) ease-in-out infinite;
  }

  /* sleeping: eyes closed, a deep breath, Zs that grow and sway as they drift. */
  [data-state="sleeping"] .eyes {
    opacity: 0;
  }
  [data-state="sleeping"] :is(.eyes-closed, .zzz) {
    opacity: 1;
  }
  [data-state="sleeping"] :is(.look),
  [data-state="sleeping"] :is(.cloud-outline, .cloud-body) > * {
    animation-play-state: paused;
  }
  [data-state="sleeping"] .motion {
    animation: breathe var(--mw-component-melli-sleep-duration) ease-in-out infinite;
  }
  [data-state="sleeping"] .shadow {
    animation: shadow-breathe var(--mw-component-melli-sleep-duration) ease-in-out infinite;
  }
  [data-state="sleeping"] .z {
    animation: drift var(--mw-component-melli-sleep-duration) ease-out infinite;
  }
  [data-state="sleeping"] .z-small {
    animation-delay: calc(var(--mw-component-melli-sleep-duration) / -2);
  }

  .is-still,
  .is-still * {
    animation: none !important;
    transition: none !important;
  }
  /* Resting: every loop holds its frame and carries on from it. */
  .is-resting,
  .is-resting * {
    animation-play-state: paused !important;
  }
  .is-still[data-state="incoming-call"] .motion {
    transform: rotate(-10deg);
  }

  /* Idle float: a soft squash at the bottom as if it sat on a cushion of air. */
  @keyframes float {
    0%, 100% { transform: scale(1.025, 0.975); }
    14% { transform: translateY(-1px) scale(1, 1); }
    50% { transform: translateY(-9px) scale(0.985, 1.015); }
    64% { transform: translateY(-8px) scale(1, 1); }
  }
  @keyframes shadow-float {
    0%, 100% { transform: scaleX(1.04); }
    50% { transform: scaleX(0.8); opacity: 0.65; }
  }
  @keyframes jelly {
    0%, 100% { transform: scale(1); }
    50% { transform: scale(1.045); }
  }
  /* A blink with a little pop, then a double blink later in the loop. */
  @keyframes blink {
    0%, 40%, 46%, 86%, 100% { transform: scaleY(1); }
    42.5% { transform: scaleY(0.08); }
    44.5% { transform: scaleY(1.12); }
    88% { transform: scaleY(0.08); }
    90% { transform: scaleY(1.08); }
    92% { transform: scaleY(0.08); }
    94% { transform: scaleY(1.1); }
  }
  /* Now and then it looks left, then right. */
  @keyframes glance {
    0%, 58%, 94%, 100% { transform: none; }
    63%, 72% { transform: translateX(-6px); }
    77%, 88% { transform: translateX(6px) translateY(-1px); }
  }
  @keyframes spin {
    to { transform: rotate(360deg); }
  }
  @keyframes hover-pop {
    0% { transform: none; }
    18% { transform: translateY(1px) scale(1.09, 0.9); }
    46% { transform: translateY(-9px) scale(0.94, 1.07); }
    72% { transform: translateY(-4px) scale(1.02, 0.98); }
    100% { transform: translateY(-5px) scale(0.98, 1.03); }
  }
  @keyframes track {
    0%, 100% { transform: translate(-4px, 0); }
    20% { transform: translate(0, -2px); }
    40% { transform: translate(4px, -1px); }
    60% { transform: translate(7px, 0); }
  }
  @keyframes wait {
    0%, 60%, 100% { opacity: 0.3; transform: translateY(0) scale(0.7); }
    16% { opacity: 1; transform: translateY(-9px) scale(1.28); }
    30% { opacity: 1; transform: translateY(-6px) scale(1); }
  }
  @keyframes sag {
    0%, 100% { transform: translateY(2px) scale(1.01, 0.99); }
    40%, 58% { transform: translateY(5px) scale(1.035, 0.965); }
    61% { transform: translate(-2.5px, 5px) scale(1.035, 0.965); }
    64% { transform: translate(2.5px, 5px) scale(1.035, 0.965); }
    67% { transform: translate(-1.5px, 5px) scale(1.035, 0.965); }
    70% { transform: translate(1px, 5px) scale(1.035, 0.965); }
    74% { transform: translateY(6px) scale(1.05, 0.95); }
  }
  @keyframes rain {
    0% { opacity: 0; transform: translateY(-24px) scale(0.8, 0.8); }
    18% { opacity: 1; transform: translateY(-14px) scale(0.9, 1.25); }
    78% { opacity: 1; transform: translateY(10px) scale(0.85, 1.35); }
    86% { opacity: 0.8; transform: translateY(15px) scale(1.4, 0.55); }
    100% { opacity: 0; transform: translateY(15px) scale(1.6, 0.3); }
  }
  @keyframes splash {
    0%, 82% { opacity: 0; transform: scale(0.3); }
    88% { opacity: 0.9; transform: scale(0.7); }
    100% { opacity: 0; transform: scale(1.5); }
  }
  @keyframes happy-hop {
    0%, 44%, 100% { transform: none; }
    6% { transform: translateY(1px) scale(1.08, 0.92); }
    16% { transform: translateY(-12px) scale(0.95, 1.06); }
    24% { transform: translateY(-13px) scale(0.98, 1.02); }
    31% { transform: translateY(1px) scale(1.07, 0.93); }
    37% { transform: translateY(-4px) scale(0.99, 1.01); }
    41% { transform: scale(1.02, 0.98); }
  }
  @keyframes shadow-hop {
    0%, 44%, 100% { transform: none; }
    20% { transform: scaleX(0.72); opacity: 0.5; }
    31% { transform: scaleX(1.06); }
    37% { transform: scaleX(0.9); }
  }
  @keyframes blush-pulse {
    0%, 44%, 100% { transform: scale(1); }
    31% { transform: scale(1.25, 1.1); }
  }
  @keyframes twinkle {
    0% { opacity: 0; transform: scale(0) rotate(-30deg); }
    12% { opacity: 1; transform: scale(1.35) rotate(20deg); }
    22% { transform: scale(0.92) rotate(40deg); }
    30% { transform: scale(1) rotate(45deg); }
    58% { opacity: 1; transform: scale(1) rotate(60deg); }
    72%, 100% { opacity: 0; transform: scale(0) rotate(100deg); }
  }
  @keyframes chime-hop {
    0%, 76%, 100% { transform: none; }
    9% { transform: translateY(2px) scale(1.13, 0.85); }
    20% { transform: translateY(-22px) scale(0.9, 1.13); }
    30% { transform: translateY(-25px) scale(0.98, 1.02); }
    42% { transform: translateY(1px) scale(1.12, 0.88); }
    52% { transform: translateY(-7px) scale(0.97, 1.04); }
    62% { transform: translateY(0) scale(1.04, 0.96); }
    70% { transform: scale(0.99, 1.01); }
  }
  @keyframes shadow-chime {
    0%, 76%, 100% { transform: none; }
    9% { transform: scaleX(1.1); }
    28% { transform: scaleX(0.66); opacity: 0.45; }
    42% { transform: scaleX(1.12); }
    52% { transform: scaleX(0.9); }
  }
  @keyframes bell-swing {
    0% { opacity: 0; transform: scale(0.3); }
    10% { opacity: 1; transform: scale(1.25); }
    16% { transform: scale(1) rotate(0); }
    26% { transform: rotate(-24deg); }
    38% { transform: rotate(18deg); }
    50% { transform: rotate(-10deg); }
    62% { transform: rotate(5deg); }
    74% { transform: rotate(-2deg); }
    84% { opacity: 1; transform: none; }
    100% { opacity: 0; transform: scale(0.6); }
  }
  @keyframes spark {
    0%, 14% { opacity: 0; transform: scale(0) rotate(0); }
    24% { opacity: 1; transform: scale(1.3) rotate(45deg); }
    34% { transform: scale(1) rotate(70deg); }
    60%, 100% { opacity: 0; transform: scale(0) rotate(140deg); }
  }
  @keyframes ring {
    0%, 36%, 100% { transform: none; }
    3% { transform: translateY(2px) scale(1.06, 0.94); }
    7% { transform: translateY(-8px) rotate(-11deg); }
    11% { transform: translateY(-8px) rotate(11deg); }
    15% { transform: translateY(-6px) rotate(-10deg); }
    19% { transform: translateY(-4px) rotate(9deg); }
    24% { transform: translateY(-1px) rotate(-5deg); }
    29% { transform: translateY(1px) rotate(3deg) scale(1.03, 0.97); }
    33% { transform: rotate(-1deg); }
  }
  @keyframes shadow-ring {
    0%, 36%, 100% { transform: none; }
    9% { transform: scaleX(0.78); opacity: 0.6; }
    29% { transform: scaleX(1.04); }
  }
  @keyframes ripple-left {
    0% { opacity: 0; transform: translateX(6px) scale(0.85); }
    12% { opacity: 1; }
    55%, 100% { opacity: 0; transform: translateX(-10px) scale(1.15); }
  }
  @keyframes ripple-right {
    0% { opacity: 0; transform: translateX(-6px) scale(0.85); }
    12% { opacity: 1; }
    55%, 100% { opacity: 0; transform: translateX(10px) scale(1.15); }
  }
  @keyframes bob {
    0%, 50%, 100% { transform: scale(1.02, 0.98); }
    25% { transform: translateY(-5px) scale(0.99, 1.01); }
    75% { transform: translateY(-3px) scale(0.99, 1.01); }
  }
  @keyframes shadow-bob {
    25% { transform: scaleX(0.88); }
    75% { transform: scaleX(0.92); }
  }
  @keyframes talk {
    0%, 100% { transform: scale(1.1, 0.4); }
    25% { transform: scale(0.9, 1.15); }
    50% { transform: scale(1.05, 0.6); }
    75% { transform: scale(0.95, 1); }
  }
  @keyframes wave {
    0% { opacity: 0; transform: translateX(-4px); }
    30% { opacity: 1; }
    80%, 100% { opacity: 0; transform: translateX(8px); }
  }
  @keyframes bounce {
    0%, 52%, 100% { transform: none; }
    5% { transform: translateY(2px) scale(1.1, 0.88); }
    13% { transform: translateY(-15px) scale(0.93, 1.08); }
    21% { transform: translateY(1px) scale(1.09, 0.9); }
    28% { transform: translateY(-9px) scale(0.96, 1.05); }
    36% { transform: translateY(1px) scale(1.05, 0.95); }
    44% { transform: scale(0.99, 1.01); }
  }
  @keyframes shadow-bounce {
    0%, 52%, 100% { transform: none; }
    13% { transform: scaleX(0.7); opacity: 0.5; }
    21% { transform: scaleX(1.08); }
    28% { transform: scaleX(0.82); }
    36% { transform: scaleX(1.04); }
  }
  @keyframes rise {
    0% { opacity: 0.5; transform: translateY(6px) scale(0.85); }
    14% { opacity: 1; transform: translateY(-12px) scale(1.15); }
    24% { transform: translateY(-8px) scale(1); }
    70% { opacity: 1; transform: translateY(-9px); }
    100% { opacity: 0.5; transform: translateY(6px) scale(0.85); }
  }
  @keyframes breathe {
    0%, 100% { transform: none; }
    45%, 55% { transform: scale(1.055, 0.945) rotate(-2deg); }
  }
  @keyframes shadow-breathe {
    45%, 55% { transform: scaleX(1.08); }
  }
  @keyframes doze {
    0%, 100% { transform: rotate(-4deg); }
    50% { transform: rotate(6deg) translateY(2px); }
  }
  @keyframes drift {
    0% { opacity: 0; transform: translate(-4px, 8px) scale(0.5) rotate(-10deg); }
    25% { opacity: 1; transform: translate(-2px, 2px) scale(1) rotate(8deg); }
    55% { opacity: 1; transform: translate(4px, -6px) scale(1.1) rotate(-6deg); }
    100% { opacity: 0; transform: translate(8px, -16px) scale(1.2) rotate(10deg); }
  }
</style>
