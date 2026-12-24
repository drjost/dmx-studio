<script lang="ts">
  // Animations: the device chain of one Session column (ADR-0061, FR-460).
  // The Session page opens a column here with "Open in Animations" (FR-489).
  import ChainView from "../ChainView.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();

  let column: string | undefined = $state();
  $effect(() => {
    if (ctx.section) column = ctx.section;
  });
</script>

<!-- @req FR-460, FR-489 -->
<ChainView show={ctx.show} send={ctx.send} bind:column onflow={() => ctx.open("Signal flow")} />
