<script lang="ts">
  // Signal flow: why a channel has its value (ADR-0060): every scene,
  // control and effect that contributes, and how they are mixed; and the
  // connection matrix (ADR-0137).
  import SignalFlow from "../SignalFlow.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();
</script>

<!-- @req FR-374, FR-375, FR-1585, FR-377, FR-1584, FR-1031, FR-1276 -->
<SignalFlow
  show={ctx.show}
  send={ctx.send}
  report={ctx.flow}
  connected={ctx.connected}
  phone={ctx.layout === "phone"}
  open={ctx.open}
  panels={ctx.panels}
  initial={Number(ctx.section) || null}
  start={ctx.section === "Connections" ? "connections" : undefined}
/>
