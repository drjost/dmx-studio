<script lang="ts">
  // Effects: the list of instances (docs/prototypes/effect-targets) and the
  // definitions they are made from (ADR-0110).
  import Definitions from "../effects/Definitions.svelte";
  import InstanceList from "../effects/InstanceList.svelte";
  import type { Popup } from "../effects/popup";
  import type { ViewTabs } from "../components/ViewBar.svelte";
  import { FLASH_WARNING } from "../lib/effects";
  import { storeTab, storedTab } from "../lib/viewbar";
  import type { ScreenContext } from "./context";
  import "../effects/effects.css";

  let { ctx }: { ctx: ScreenContext } = $props();

  // @req FR-1082
  let tab = $state<"Effects" | "Definitions">(
    storedTab("Effects") === "Definitions" ? "Definitions" : "Effects",
  );
  function pick(next: "Effects" | "Definitions") {
    tab = next;
    storeTab("Effects", next);
  }
  let focus: { name: string; popup: Popup } | undefined = $state();
  function openInstance(name: string, panel: "menu" | "targets") {
    focus = { name, popup: { kind: panel } };
    pick("Effects");
  }

  const tabs: ViewTabs = $derived({
    label: "Effects and definitions",
    items: [
      { id: "Effects", label: "In the show" },
      { id: "Definitions", label: "Definitions" },
    ],
    chosen: tab,
    onPick: (id) => pick(id === "Definitions" ? "Definitions" : "Effects"),
  });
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

<!-- @req FR-981, FR-1099, FR-1100, FR-1103 -->
<div class="effect-screen">
  {#if tab === "Effects"}
    <InstanceList {ctx} {tabs} {warnings} {focus} focused={() => (focus = undefined)} />
  {:else}
    <Definitions {ctx} {tabs} {warnings} {openInstance} />
  {/if}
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
