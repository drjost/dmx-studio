<script lang="ts">
  // Live (ADR-0063): the fixed strip with the masters next to the control
  // pages on wide screens; on the phone the masters are in the shell's bar.
  // Scenes, palettes and the position pad open as panels (FR-525, FR-937, Q-277). The Session page
  // is hidden, its code stays (FR-1260, ADR-0137).
  import { setContext, untrack } from "svelte";
  import ControlPages from "../ControlPages.svelte";
  import Masters from "../Masters.svelte";
  import Palettes from "../Palettes.svelte";
  import PositionPad from "../PositionPad.svelte";
  import Scenes from "../Scenes.svelte";
  import TempoLaunch from "../components/TempoLaunch.svelte";
  import Panel from "./Panel.svelte";
  import { storedRight, storeRight } from "../lib/viewbar";
  import { OPEN_VIEW, type OpenView, type ScreenContext } from "./context";
  import { LIVE_PANELS as PANELS, type LivePanel } from "../lib/session";
  import { paletteButtonLabel } from "../lib/palettes";

  let { ctx }: { ctx: ScreenContext } = $props();

  // @req FR-910
  setContext<OpenView>(OPEN_VIEW, (view, section) => ctx.open(view, section));

  const wide = $derived(ctx.layout === "wide");
  // @req FR-1087: the panel beside the page is open again as it was left.
  let panel: LivePanel | undefined = $state(
    untrack(() =>
      ctx.panels === "side" ? PANELS.find((p) => p === storedRight("Live")) : undefined,
    ),
  );
  function choose(next: LivePanel | undefined) {
    panel = next;
    if (ctx.panels === "side") storeRight("Live", next ?? "");
  }
  let tempo = $state(false);

  // @req FR-1094, FR-937
  const toggles = $derived(
    PANELS.map((p) => ({
      // @req FR-1132
      label:
        p === "Palettes"
          ? paletteButtonLabel(ctx.show)
          : p === "Scenes" && wide && ctx.show.current_scene !== undefined
            ? `Scenes · ${ctx.show.current_scene}`
            : p,
      pressed: panel === p,
      onToggle: () => choose(panel === p ? undefined : p),
    })),
  );
</script>

{#snippet sidePanel()}
  {#if panel}
    {const open = $derived(panel)}
    <Panel
      title={open}
      mode={ctx.panels}
      bare={open === "Palettes"}
      onclose={() => choose(undefined)}
    >
      {#if open === "Scenes"}
        <!-- @req FR-525 -->
        <!-- @req FR-1139: no editing of scenes on the phone. -->
        <Scenes show={ctx.show} selection={ctx.selection} send={ctx.send} editable={wide} />
      {:else if open === "Palettes"}
        <!-- @req FR-930, FR-937, FR-058, FR-940 -->
        <Palettes
          show={ctx.show}
          selection={ctx.selection}
          send={ctx.send}
          onclose={() => choose(undefined)}
        />
      {:else}
        <!-- @req FR-036, FR-038, FR-937 -->
        <PositionPad show={ctx.show} selection={ctx.selection} send={ctx.send} />
      {/if}
    </Panel>
  {/if}
{/snippet}

<div class={["live", { wide }]}>
  {#if wide}
    <!-- @req FR-553, FR-380: the fixed strip beside every page, also in edit mode. -->
    <Masters show={ctx.show} send={ctx.send} place="strip" />
  {/if}
  <div class="pages">
    <!-- @req FR-435, FR-545 -->
    <ControlPages
      show={ctx.show}
      selection={ctx.selection}
      send={ctx.send}
      phone={!wide}
      ontempo={wide ? () => (tempo = true) : undefined}
      onconnections={() => ctx.open("Signal flow", "Connections")}
      {toggles}
      panel={panel ? sidePanel : undefined}
    />
    {#if tempo && wide}
      <TempoLaunch show={ctx.show} send={ctx.send} onclose={() => (tempo = false)} />
    {/if}
  </div>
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
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .live:not(.wide) .pages {
    height: auto;
  }
</style>
