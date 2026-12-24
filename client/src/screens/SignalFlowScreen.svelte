<script lang="ts">
  // Signal flow: why a channel has its value (ADR-0060). Placeholder until
  // the mixing step builds it.
  import Placeholder from "./Placeholder.svelte";
  import type { ScreenContext } from "./context";

  // The context arrives like on every screen; the placeholder shows once the show is there.
  let props: { ctx: ScreenContext } = $props();
</script>

{#if props.ctx.show}
  <Placeholder
    title="Signal flow"
    text="Here you will see why a channel has its value: every scene, control and animation that contributes, and how they are mixed."
  />
{/if}
