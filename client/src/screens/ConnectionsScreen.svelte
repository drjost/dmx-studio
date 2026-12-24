<script lang="ts">
  // The connection matrix of controls and targets. Placeholder until the
  // linking step builds it.
  import Placeholder from "./Placeholder.svelte";
  import type { ScreenContext } from "./context";

  // The context arrives like on every screen; the placeholder shows once the show is there.
  let props: { ctx: ScreenContext } = $props();
</script>

{#if props.ctx.show}
  <Placeholder
    title="Connections"
    text="Here you will see which control is linked to which scene, group or animation, in one matrix."
  />
{/if}
