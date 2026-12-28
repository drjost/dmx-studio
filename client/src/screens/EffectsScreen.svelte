<script lang="ts">
  // Effects: the effects tree with the instances and the definitions they are
  // made from (ADR-0110, ADR-0137).
  import InstanceList from "../effects/InstanceList.svelte";
  import { FLASH_WARNING } from "../lib/effects";
  import type { ScreenContext } from "./context";
  import "../effects/effects.css";

  let { ctx }: { ctx: ScreenContext } = $props();
</script>

{#snippet warnings()}
  <!-- @req NFR-072 -->
  {#each ctx.show.refused_effects ?? [] as message, i (i)}
    <p class="warning" role="alert">⚠ {message}</p>
  {/each}
  <!-- @req FR-838 -->
  {#each ctx.show.flashing_effects ?? [] as flashing (flashing)}
    <p class="warning" role="alert">⚠ {flashing}: {FLASH_WARNING}</p>
  {/each}
{/snippet}

<!-- @req FR-981, FR-1103, FR-1300 -->
<div class="effect-screen">
  <InstanceList {ctx} {warnings} />
</div>

<style>
  .effect-screen {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .warning {
    margin: 0;
    padding: 4px 16px;
    font-size: 13px;
    color: var(--warn-text);
  }
</style>
