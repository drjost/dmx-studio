<script lang="ts">
  // Effects: the effects tree with the instances and the definitions they are
  // made from (ADR-0110, ADR-0137).
  import InstanceList from "../effects/InstanceList.svelte";
  import type { ScreenContext } from "./context";
  import "../effects/effects.css";

  let { ctx }: { ctx: ScreenContext } = $props();
</script>

<!-- @req FR-981, FR-1103, FR-1627 -->
<div class="effect-screen">
  <InstanceList {ctx} />
</div>

<style>
  .effect-screen {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
</style>
