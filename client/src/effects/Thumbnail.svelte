<script lang="ts">
  // The response of a Map, Curve, Range or Wave step from input 0 to 1 (FR-834).
  import { curvePath, response } from "../lib/effects";
  import type { EffectStep } from "../protocol/EffectStep";

  let { step }: { step: EffectStep } = $props();

  const path = $derived(curvePath((x) => response(step, x) ?? 0, 40, 18));
</script>

<!-- @req FR-834 -->
<svg width="44" height="22" viewBox="-2 -2 44 22" role="img" aria-label="Response of the step">
  <rect x="-2" y="-2" width="44" height="22" rx="4" style="fill: var(--bg); stroke: var(--line)"
  ></rect>
  <path d={path} fill="none" style="stroke: var(--accent-text)" stroke-width="1.5"></path>
</svg>
