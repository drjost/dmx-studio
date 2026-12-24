<script lang="ts">
  // Live (ADR-0063): the fixed strip with the masters next to the control
  // pages on wide screens; on the phone the masters are in the shell's bar.
  // Scenes and palettes open as panels until the Session page and the edit
  // drawer of later steps take them over (Q-277).
  import ControlPages from "../ControlPages.svelte";
  import Masters from "../Masters.svelte";
  import Palettes from "../Palettes.svelte";
  import PositionPad from "../PositionPad.svelte";
  import Scenes from "../Scenes.svelte";
  import Panel from "./Panel.svelte";
  import Placeholder from "./Placeholder.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();

  type LivePanel = "Scenes" | "Palettes" | "Session";
  const PANELS: LivePanel[] = ["Scenes", "Palettes", "Session"];
  let panel: LivePanel | undefined = $state();
  const wide = $derived(ctx.layout === "wide");
</script>

<div class={["live", { wide }]}>
  {#if wide}
    <!-- @req FR-553 -->
    <Masters show={ctx.show} send={ctx.send} place="strip" />
  {/if}
  <div class="pages">
    <div class="toolbar" role="toolbar" aria-label="Live panels">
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
        <ControlPages
          show={ctx.show}
          selection={ctx.selection}
          send={ctx.send}
          width={ctx.width}
          height={ctx.height}
          phone={!wide}
        />
      </div>
      {#if panel}
        <Panel title={panel} mode={ctx.panels} onclose={() => (panel = undefined)}>
          {#if panel === "Scenes"}
            <Scenes show={ctx.show} selection={ctx.selection} send={ctx.send} />
          {:else if panel === "Palettes"}
            <!-- @req FR-057, FR-058, FR-063 -->
            <Palettes show={ctx.show} selection={ctx.selection} send={ctx.send} />
            <!-- @req FR-036, FR-038 -->
            <PositionPad show={ctx.show} selection={ctx.selection} send={ctx.send} />
          {:else}
            <Placeholder
              title="Session"
              text="Here you will launch scenes by row and clips by column, in time with the music."
            />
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
