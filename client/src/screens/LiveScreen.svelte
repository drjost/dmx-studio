<script lang="ts">
  // Live (ADR-0063): the fixed strip with the masters next to the control
  // pages on wide screens; on the phone the masters are in the shell's bar.
  // Scenes, palettes and the position pad open as panels (FR-525, FR-937, Q-277); the Session page is
  // a Live page beside the control pages (FR-440, ADR-0061).
  import { setContext } from "svelte";
  import ControlPages from "../ControlPages.svelte";
  import SessionBar from "../SessionBar.svelte";
  import Masters from "../Masters.svelte";
  import Palettes from "../Palettes.svelte";
  import PositionPad from "../PositionPad.svelte";
  import Scenes from "../Scenes.svelte";
  import Session from "../Session.svelte";
  import Panel from "./Panel.svelte";
  import { OPEN_VIEW, type OpenView, type ScreenContext } from "./context";
  import { LIVE_PANELS as PANELS, type LivePanel } from "../lib/session";
  import { paletteButtonLabel } from "../lib/palettes";

  let { ctx }: { ctx: ScreenContext } = $props();

  // @req FR-910
  setContext<OpenView>(OPEN_VIEW, (view, section) => ctx.open(view, section));

  let panel: LivePanel | undefined = $state();
  /** Whether the Session page is shown instead of the control pages (the last page tab). */
  let session = $state(false);
  const wide = $derived(ctx.layout === "wide");
</script>

<div class={["live", { wide }]}>
  {#if wide}
    <!-- @req FR-553, FR-380: the fixed strip beside every page, also in edit mode. -->
    <Masters show={ctx.show} send={ctx.send} place="strip" />
  {/if}
  <div class="pages">
    <!-- @req FR-440, FR-435, FR-545 -->
    <ControlPages
      show={ctx.show}
      selection={ctx.selection}
      send={ctx.send}
      phone={!wide}
      bind:session
      onconnections={() => ctx.open("Connections")}
    >
      {#snippet barExtra()}
        {#each PANELS as p (p)}
          <button
            type="button"
            aria-pressed={panel === p}
            onclick={() => (panel = panel === p ? undefined : p)}
          >
            <!-- @req FR-937 -->
            <!-- @req FR-1132 -->
            {p === "Palettes"
              ? paletteButtonLabel(ctx.show)
              : p === "Scenes" && wide && ctx.show.current_scene !== undefined
                ? `Scenes · ${ctx.show.current_scene}`
                : p}
          </button>
        {/each}
      {/snippet}
      {#snippet sessionBar()}
        <SessionBar show={ctx.show} send={ctx.send} />
      {/snippet}
      {#snippet sessionBody()}
        <!-- @req FR-440, FR-506, FR-507 -->
        <Session show={ctx.show} send={ctx.send} phone={!wide} />
      {/snippet}
    </ControlPages>
  </div>
  {#if panel}
    <Panel
      title={panel}
      mode={ctx.panels}
      bare={panel === "Palettes"}
      onclose={() => (panel = undefined)}
    >
      {#if panel === "Scenes"}
        <!-- @req FR-525 -->
        <!-- @req FR-1139: no editing of scenes on the phone. -->
        <Scenes show={ctx.show} selection={ctx.selection} send={ctx.send} editable={wide} />
      {:else if panel === "Palettes"}
        <!-- @req FR-930, FR-937, FR-058, FR-940 -->
        <Palettes
          show={ctx.show}
          selection={ctx.selection}
          send={ctx.send}
          onclose={() => (panel = undefined)}
        />
      {:else}
        <!-- @req FR-036, FR-038, FR-937 -->
        <PositionPad show={ctx.show} selection={ctx.selection} send={ctx.send} />
      {/if}
    </Panel>
  {/if}
</div>

<style>
  /* Full height and edge to edge like the board: the page bar and the strip
     reach the borders of the work area. */
  .live.wide {
    display: flex;
    margin: calc(-1 * var(--pad));
    height: calc(100% + 2 * var(--pad));
    min-height: 0;
  }
  .pages {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .live:not(.wide) .pages {
    height: auto;
  }
</style>
