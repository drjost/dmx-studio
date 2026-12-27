<script lang="ts">
  // The ? popover of Signal flow: the description of the sub-view and the
  // colours of the sources.
  import { FLOW_DESCRIPTION, FLOW_LEGEND } from "../lib/flowboard";

  let { by }: { by: "fixture" | "control" } = $props();
</script>

<!-- @req FR-1086, FR-1104 -->
<span>{FLOW_DESCRIPTION[by]}</span>
<span class="legend">
  {#each FLOW_LEGEND as l (l.name)}
    <span><span class="sq" style:background={l.colour}></span> {l.name}</span>
  {/each}
</span>

<style>
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }
  .sq {
    display: inline-block;
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }
</style>
