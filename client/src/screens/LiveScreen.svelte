<script lang="ts">
  // Live (ADR-0063): the fixed strip with the masters next to the control
  // pages on wide screens; on the phone the masters are in the shell's bar.
  // Scenes and palettes open as panels (FR-525, Q-277); the Session page is
  // a Live page beside the control pages (FR-440, ADR-0061).
  import ControlPages from "../ControlPages.svelte";
  import Masters from "../Masters.svelte";
  import Palettes from "../Palettes.svelte";
  import PositionPad from "../PositionPad.svelte";
  import Scenes from "../Scenes.svelte";
  import Session from "../Session.svelte";
  import Panel from "./Panel.svelte";
  import type { ScreenContext } from "./context";
  import { LIVE_PANELS as PANELS, type LivePanel } from "../lib/session";

  let { ctx }: { ctx: ScreenContext } = $props();

  let panel: LivePanel | undefined = $state();
  /** Whether the Session page is shown instead of the control pages. */
  let session = $state(false);
  const wide = $derived(ctx.layout === "wide");
</script>

<div class={["live", { wide }]}>
  {#if wide}
    <!-- @req FR-553, FR-380: the fixed strip beside every page, also in edit mode. -->
    <Masters show={ctx.show} send={ctx.send} place="strip" />
  {/if}
  <div class="pages">
    <div class="toolbar" role="toolbar" aria-label="Live panels">
      <!-- @req FR-440 -->
      <button type="button" aria-pressed={session} onclick={() => (session = !session)}>
        Session
      </button>
      <!-- @req FR-435 -->
      <button type="button" onclick={() => ctx.open("Connections")}>Connections</button>
      {#each PANELS as p (p)}
        <button
          type="button"
          aria-pressed={panel === p}
          onclick={() => (panel = panel === p ? undefined : p)}
        >
          {p}
        </button>
      {/each}
    </div>
    <div class="row">
      <div class="grow">
        {#if session}
          <!-- @req FR-440, FR-506, FR-507 -->
          <Session
            show={ctx.show}
            send={ctx.send}
            phone={!wide}
            openChain={(column) => ctx.open("Animations", column)}
          />
        {:else}
          <ControlPages show={ctx.show} selection={ctx.selection} send={ctx.send} phone={!wide} />
        {/if}
      </div>
      {#if panel}
        <Panel title={panel} mode={ctx.panels} onclose={() => (panel = undefined)}>
          {#if panel === "Scenes"}
            <!-- @req FR-525 -->
            <Scenes show={ctx.show} selection={ctx.selection} send={ctx.send} />
          {:else}
            <!-- @req FR-057, FR-058, FR-063 -->
            <Palettes show={ctx.show} selection={ctx.selection} send={ctx.send} />
            <!-- @req FR-036, FR-038 -->
            <PositionPad show={ctx.show} selection={ctx.selection} send={ctx.send} />
          {/if}
        </Panel>
      {/if}
    </div>
  </div>
</div>

<style>
  .live.wide {
    display: flex;
    gap: var(--pad);
    min-height: 100%;
  }
  .pages {
    flex: 1;
    min-width: 0;
  }
  .toolbar {
    display: flex;
    gap: var(--gap);
    margin-bottom: var(--gap);
  }
  .toolbar button[aria-pressed="true"] {
    border-color: var(--accent);
    color: var(--accent);
  }
  .row {
    display: flex;
    gap: var(--pad);
    align-items: flex-start;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
</style>
