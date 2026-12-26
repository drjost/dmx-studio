<script lang="ts">
  // Signal flow: why a channel has its value (ADR-0060): every scene,
  // control and animation that contributes, and how they are mixed.
  import SignalFlow from "../SignalFlow.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();
</script>

<!-- @req FR-374, FR-375, FR-376, FR-377, FR-378, FR-379 -->
<SignalFlow
  show={ctx.show}
  send={ctx.send}
  report={ctx.flow}
  connected={ctx.connected}
  initial={Number(ctx.section) || null}
/>
