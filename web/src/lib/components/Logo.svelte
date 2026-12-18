<script lang="ts" module>
  let counter = 0;
</script>

<script lang="ts">
  /**
   * Brand mark: a bold D on a dark tile, struck through by a pulse
   * (ECG) line. Fixed brand colours by design — the mark stays the
   * same across accent palettes/themes. `animated` draws the pulse
   * line in (used on the login hero); reduced-motion disables it.
   */
  let {
    size = 36,
    animated = false,
  }: {
    size?: number;
    animated?: boolean;
  } = $props();

  const gradId = `logo-grad-${++counter}`;
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 64 64"
  fill="none"
  aria-hidden="true"
  focusable="false"
>
  <defs>
    <linearGradient id={gradId} x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#22304f" />
      <stop offset="1" stop-color="#0b1220" />
    </linearGradient>
  </defs>
  <rect width="64" height="64" rx="15" fill={`url(#${gradId})`} />
  <path
    fill-rule="evenodd"
    clip-rule="evenodd"
    d="M20 13h11c10 0 17 8 17 19s-7 19-17 19H20V13Zm7 7v24h4c6 0 10-5 10-12s-4-12-10-12h-4Z"
    fill="#ffffff"
  />
  <polyline
    class:pulse-animated={animated}
    points="5,32 19,32 24,21 30,43 35,32 59,32"
    stroke="#ff8a3d"
    stroke-width="4"
    stroke-linecap="round"
    stroke-linejoin="round"
    fill="none"
    pathLength="100"
  />
</svg>

<style>
  .pulse-animated {
    stroke-dasharray: 100;
    stroke-dashoffset: 100;
    animation: logo-pulse 3.2s ease-in-out infinite;
  }
  @keyframes logo-pulse {
    0% {
      stroke-dashoffset: 100;
      opacity: 0.55;
    }
    45% {
      stroke-dashoffset: 0;
      opacity: 1;
    }
    100% {
      stroke-dashoffset: 0;
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pulse-animated {
      animation: none;
      stroke-dashoffset: 0;
    }
  }
</style>
