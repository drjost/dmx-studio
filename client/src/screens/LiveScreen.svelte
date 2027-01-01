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
  import { scenesToggle } from "../lib/scenes";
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
  // @req FR-1621: leaving Live while editing also ends the top bar override.
  let editing = $state(false);
  $effect(() => {
    if (!editing) return;
    const notify = untrack(() => ctx.onLiveEdit);
    notify?.(true);
    return () => notify?.(false);
  });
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

  const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
  // @req FR-1267
  const subtitle = $derived(
    panel === "Scenes"
      ? ctx.show.current_scene !== undefined
        ? `Current: ${ctx.show.current_scene}`
        : count(ctx.show.scenes.length, "scene")
      : panel === "Palettes"
        ? ctx.show.master_palette !== undefined
          ? `Master: ${ctx.show.master_palette}`
          : count(ctx.show.palettes.length, "palette")
        : `${count(ctx.selection.length, "fixture")} selected`,
  );

  // @req FR-1094, FR-937
  const toggles = $derived(
    PANELS.map((p) => ({
      // @req FR-1132
      label:
        p === "Palettes"
          ? paletteButtonLabel(ctx.show)
          : p === "Scenes"
            ? scenesToggle(ctx.show, wide)
            : p,
      pressed: panel === p,
      onToggle: () => choose(panel === p ? undefined : p),
    })),
  );
</script>

{#snippet content(open: LivePanel)}
  {#if open === "Scenes"}
    <!-- @req FR-525 -->
    <!-- @req FR-1139: no editing of scenes on the phone. -->
    <Scenes show={ctx.show} selection={ctx.selection} send={ctx.send} editable={wide} />
  {:else if open === "Palettes"}
    <!-- @req FR-930, FR-937, FR-058, FR-940 -->
    <Palettes show={ctx.show} selection={ctx.selection} send={ctx.send} />
  {:else}
    <!-- @req FR-036, FR-038, FR-937 -->
    <PositionPad show={ctx.show} selection={ctx.selection} send={ctx.send} />
  {/if}
{/snippet}

{#snippet sidePanel()}
  {#if panel}
    {const open = $derived(panel)}
    {#if ctx.panels === "side"}
      <!-- @req FR-1267, FR-1268: the head and width of the right panel of Setup. -->
      <div class="dock live-panel" role="dialog" aria-modal="false" aria-labelledby="live-panel">
        <div class="dock-head head">
          <div class="titles">
            <h2 id="live-panel">{open}</h2>
            <span class="sub">{subtitle}</span>
          </div>
          <button
            type="button"
            class="close"
            aria-label={`Close ${open}`}
            onclick={() => choose(undefined)}
          >
            ×
          </button>
        </div>
        <div class={["content", { full: open === "Palettes" }]}>
          {@render content(open)}
        </div>
      </div>
    {:else}
      <Panel
        title={open}
        mode={ctx.panels}
        full={open === "Palettes"}
        onclose={() => choose(undefined)}
      >
        {@render content(open)}
      </Panel>
    {/if}
  {/if}
{/snippet}

<div class={["live", { wide }]}>
  {#if wide && !editing}
    <!-- @req FR-553, FR-1621 -->
    <Masters show={ctx.show} send={ctx.send} place="strip" />
  {/if}
  <div class="pages">
    <!-- @req FR-435, FR-545 -->
    <ControlPages
      bind:editing
      show={ctx.show}
      selection={ctx.selection}
      send={ctx.send}
      phone={!wide}
      ontempo={wide ? () => (tempo = true) : undefined}
      onconnections={() => ctx.open("Signal flow", "Connections")}
      {toggles}
      panel={panel ? sidePanel : undefined}
      docked={ctx.panels === "side"}
      onproperties={() => {
        if (ctx.panels === "side" && panel) choose(undefined);
      }}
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
  /* The width of the Properties panel of Setup (FR-1267). */
  .live-panel {
    width: 340px;
  }
  .head {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
  .titles {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .close {
    width: 40px;
    padding: 0;
    font-size: 18px;
    color: var(--muted);
  }
  .content {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 14px 16px;
  }
  /* Palettes scroll themselves and keep their footer at the bottom. */
  .content.full {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 0;
  }
</style>
