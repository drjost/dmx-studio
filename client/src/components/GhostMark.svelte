<script lang="ts">
  // Where the fixtures of a group channel are, over its fader: a line, or a
  // band from the lowest to the highest (FR-1405). It lies in a box as long
  // as the track and lets presses through.
  import type { Ghost } from "../lib/channelsview";

  let { ghost, vertical = false }: { ghost: Ghost; vertical?: boolean } = $props();
</script>

<!-- @req FR-1405, FR-1406 -->
<span
  class={["ghostmark", { vertical }]}
  role="img"
  aria-label={`Output ${ghost.text}`}
  data-low={ghost.low}
  data-high={ghost.high}
  style={`--low: ${ghost.low / 100}; --span: ${(ghost.high - ghost.low) / 100}`}
></span>

<style>
  /* The knob travels the track less its own length, as the mark of FR-722 does. */
  .ghostmark {
    position: absolute;
    z-index: 1;
    top: 50%;
    height: 18px;
    transform: translateY(-50%);
    left: calc(var(--fader-knob-along) / 2 + (100% - var(--fader-knob-along)) * var(--low) - 2px);
    width: calc((100% - var(--fader-knob-along)) * var(--span) + 4px);
    border-radius: 2px;
    border: 1px solid var(--text);
    background: color-mix(in srgb, var(--text) 30%, transparent);
    box-sizing: border-box;
    pointer-events: none;
  }
  .ghostmark.vertical {
    top: auto;
    transform: translateX(-50%);
    left: 50%;
    bottom: calc(var(--fader-knob-along) / 2 + (100% - var(--fader-knob-along)) * var(--low) - 2px);
    width: 26px;
    height: calc((100% - var(--fader-knob-along)) * var(--span) + 4px);
  }
</style>
