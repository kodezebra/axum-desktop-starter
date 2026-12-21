<script lang="ts">
  /**
   * Brand mark: the supplied logo artwork (`web/public/logo.png`,
   * generated from the root `logo.png`). `animated` keeps a gentle
   * pulse for hero placements; reduced-motion disables it.
   */
  let {
    size = 36,
    animated = false,
  }: {
    size?: number;
    animated?: boolean;
  } = $props();
</script>

<img
  src="/logo.png"
  alt=""
  aria-hidden="true"
  width={size}
  height={size}
  class="logo-img"
  class:pulse-animated={animated}
  style={`width:${size}px;height:${size}px`}
/>

<style>
  .logo-img {
    object-fit: contain;
    user-select: none;
  }
  .pulse-animated {
    animation: logo-pulse 3.2s ease-in-out infinite;
  }
  @keyframes logo-pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.8;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pulse-animated {
      animation: none;
    }
  }
</style>
