<script lang="ts">
  // Effects: the list of instances (docs/prototypes/effect-targets) and the
  // definitions they are made from (ADR-0110).
  import Definitions from "../effects/Definitions.svelte";
  import InstanceList from "../effects/InstanceList.svelte";
  import type { Popup } from "../effects/popup";
  import { FLASH_WARNING } from "../lib/effects";
  import type { ScreenContext } from "./context";
  import "../effects/effects.css";

  let { ctx }: { ctx: ScreenContext } = $props();

  let tab = $state<"Effects" | "Definitions">("Effects");
  let focus: { name: string; popup: Popup } | undefined = $state();
  function openInstance(name: string, panel: "menu" | "targets") {
    focus = { name, popup: { kind: panel } };
    tab = "Effects";
  }
</script>

<!-- @req FR-981 -->
<div class="effect-screen">
  <header>
    <h1>Effects</h1>
    <div class="tabs" role="tablist" aria-label="Effects and definitions">
      {#each ["Effects", "Definitions"] as const as name (name)}
        <button
          type="button"
          role="tab"
          aria-selected={tab === name}
          class={{ on: tab === name }}
          onclick={() => (tab = name)}
        >
          {name === "Effects" ? "In the show" : name}
        </button>
      {/each}
    </div>
  </header>
  <!-- @req NFR-072 -->
  {#each ctx.show.refused_effects ?? [] as message, i (i)}
    <p class="warning" role="alert">⚠ {message}</p>
  {/each}
  <!-- @req FR-838 -->
  {#each ctx.show.flashing_effects ?? [] as flashing (flashing)}
    <p class="warning" role="alert">⚠ {flashing}: {FLASH_WARNING}</p>
  {/each}

  {#if tab === "Effects"}
    <InstanceList {ctx} {focus} focused={() => (focus = undefined)} />
  {:else}
    <div class="definitions">
      <Definitions {ctx} {openInstance} />
    </div>
  {/if}
</div>

<style>
  .effect-screen {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--line);
  }
  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
  }
  .tabs {
    display: flex;
    gap: 4px;
  }
  .tabs button {
    min-height: 32px;
    padding: 0 12px;
    background: transparent;
    font-weight: 600;
  }
  .tabs button.on {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: #d6e6ff;
  }
  .warning {
    margin: 0;
    padding: 4px 16px;
    font-size: 13px;
    color: var(--warn-text);
  }
  .definitions {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 16px 0;
  }
</style>
