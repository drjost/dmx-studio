<script lang="ts">
  // Live keeps its four-column order in portrait and the original grid in landscape.
  // The masters stay in the bar of the shell.
  import { onPageRequest } from "../lib/navigate";
  import { setContext } from "svelte";
  import type { Layout } from "../protocol/Layout";
  import { OPEN_VIEW, type OpenView, type ScreenContext } from "../screens/context";
  import { chooseLayout, chosenLayout, pageTabs, phoneGrid, stepPage } from "../lib/controlpages";
  import { cardMinHeight, phoneSubtitle, phoneTempo } from "../lib/phone";
  import { displayMinHeight, isDisplay, phoneStatus, statusView } from "../lib/displays";
  import PhoneControl from "./PhoneControl.svelte";
  import PlacementMark from "../components/PlacementMark.svelte";
  import { placementCount } from "../lib/placements";
  import PhoneSheet from "./PhoneSheet.svelte";
  import Palettes from "../Palettes.svelte";
  import TempoLaunch from "../components/TempoLaunch.svelte";

  import SceneBlock from "../components/SceneBlock.svelte";
  import { pageSize } from "../lib/pages";
  // @req FR-1634
  let {
    ctx,
    picker = $bindable(false),
    page = $bindable(0),
  }: { ctx: ScreenContext; picker?: boolean; page?: number } = $props();
  const landscape = $derived(ctx.width > ctx.height);

  // @req FR-910
  setContext<OpenView>(OPEN_VIEW, (view, section) => ctx.open(view, section));

  let choice = $state(0);
  const layout: Layout | undefined = $derived.by(() => {
    void choice;
    return chosenLayout(localStorage, ctx.show.layouts);
  });

  /** Whether the Palettes sheet is open (FR-949). */
  let palettes = $state(false);
  /** Whether the Tempo and launch sheet is open (FR-1090, FR-444). */
  let tempo = $state(false);

  // @req FR-1062: a button of this device asks for a page.
  $effect(() =>
    onPageRequest((request) => {
      // @req FR-1271, FR-1272
      if (request.step !== undefined) {
        step(request.step);
        return;
      }
      // @req FR-1260: an old request for the Session page shows nothing.
      if (request.page === undefined) return;
      const found = layout?.pages.findIndex((p) => p.name === request.page) ?? -1;
      if (found < 0) return;
      page = found;
    }),
  );

  const current = $derived(layout ? Math.min(page, Math.max(layout.pages.length - 1, 0)) : 0);
  const shown = $derived(layout?.pages[current]);
  // @req FR-504: 4 columns in page order, every control at least 2 cells high.
  // @req FR-914: displays are as high as what they show.
  const placed = $derived(
    shown
      ? landscape
        ? shown.controls
        : phoneGrid(shown.controls, (c) =>
            isDisplay(c) ? displayMinHeight(c, ctx.show) : cardMinHeight(c),
          )
      : [],
  );

  // @req FR-914: tempo and beat of the first Status display in the top bar.
  const hasStatus = $derived(!!shown && !!phoneStatus(shown.controls));
  let now = $state(Date.now());
  $effect(() => {
    if (!hasStatus) return;
    const id = setInterval(() => (now = Date.now()), 100);
    return () => clearInterval(id);
  });
  $effect(() => {
    if (hasStatus) {
      const view = statusView(ctx.show, now);
      phoneTempo.set({ bpm: view.bpm, beat: view.beat, beats: view.beats });
    } else phoneTempo.set(null);
    return () => phoneTempo.set(null);
  });

  // The header shows the page beside the title.
  $effect(() => {
    phoneSubtitle.set(shown?.name ?? "");
    return () => phoneSubtitle.set("");
  });

  // @req FR-1270
  function step(delta: 1 | -1) {
    page = stepPage(layout?.pages.length ?? 0, current, delta);
  }

  function choose(name: string) {
    chooseLayout(localStorage, name);
    choice += 1;
    page = 0;
  }
</script>

<!-- @req FR-505 -->
{#if $phoneTempo}
  <!-- @req FR-914 -->
  <div class="beat mono">
    {$phoneTempo.bpm} BPM
    <span role="img" aria-label={`Beat ${$phoneTempo.beat} of ${$phoneTempo.beats}`}>
      {#each { length: $phoneTempo.beats }, i (i)}{i === $phoneTempo.beat - 1 ? "●" : "○"}{/each}
    </span>
  </div>
{/if}
<div class="scene"><SceneBlock show={ctx.show} send={ctx.send} editable /></div>
{#if picker}
  <PhoneSheet title="Live" onclose={() => (picker = false)}>
    <div class="tabs">
      {#if ctx.show.layouts.length > 1 && layout}
        <select
          class="layouts pfield"
          aria-label="Layout"
          value={layout.name}
          onchange={(e) => choose((e.target as HTMLSelectElement).value)}
        >
          {#each ctx.show.layouts as l (l.name)}
            <option value={l.name}>{l.name}</option>
          {/each}
        </select>
      {/if}
      {#if layout}
        <select
          class="pfield"
          aria-label="Live pages"
          value={current}
          onchange={(e) => {
            page = Number(e.currentTarget.value);
            picker = false;
          }}
        >
          {#each pageTabs(layout) as { index, name } (name)}
            <option value={index}>{name}</option>
          {/each}
        </select>
      {/if}
      <!-- @req FR-949 -->
      <button
        type="button"
        class="open-palettes"
        aria-haspopup="dialog"
        onclick={() => {
          picker = false;
          palettes = true;
        }}
      >
        Palettes
      </button>
      <!-- @req FR-1090, FR-444, FR-1552: BPM, tap and launch quantisation stay reachable on
       the phone now that the Session page is hidden, as "Tempo and launch" in
       the menu of Live does on wide screens (FR-1263). -->
      <button
        type="button"
        class="open-tempo"
        aria-haspopup="dialog"
        aria-label="Tempo and launch"
        onclick={() => {
          picker = false;
          tempo = true;
        }}
      >
        Tempo
      </button>
    </div>
  </PhoneSheet>{/if}

{#if tempo}
  <PhoneSheet title="Tempo and launch" onclose={() => (tempo = false)}>
    <TempoLaunch show={ctx.show} send={ctx.send} onclose={() => (tempo = false)} sheet />
  </PhoneSheet>
{/if}

{#if palettes}
  <PhoneSheet title="Palettes" onclose={() => (palettes = false)}>
    <Palettes show={ctx.show} selection={ctx.selection} send={ctx.send} phone />
  </PhoneSheet>
{/if}

<!-- @req FR-505: a page starts at its top, wherever the page before was scrolled to -->
{#key `${layout?.name}:${current}`}
  <div class="scroll">
    {#if !layout}
      <p class="note">
        No layout yet. Make one in the Page editor under More; the controls then show here.
      </p>
    {:else}
      <!-- @req FR-1622, FR-504 -->
      <div
        class={["grid", { landscape }]}
        style:--columns={pageSize(shown).columns}
        style:--rows={pageSize(shown).rows}
      >
        {#each placed as control (`${control.name}:${control.x}:${control.y}`)}
          <div
            class="cell"
            style:grid-column={`${control.x} / span ${control.w}`}
            style:grid-row={`${control.y} / span ${control.h}`}
          >
            <PhoneControl {control} show={ctx.show} selection={ctx.selection} send={ctx.send} />
            <PlacementMark count={placementCount(ctx.show.layouts, control)} />
          </div>
        {/each}
      </div>
    {/if}
  </div>
{/key}

<style>
  .beat {
    padding: 2px 10px;
    color: var(--accent-text);
    font-size: var(--fs-small);
  }
  .scene {
    padding: 4px 8px;
    flex-shrink: 0;
  }
  .scene :global(.sceneblock) {
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  .scene :global(.cap) {
    display: none;
  }
  .scene :global(.sceneblock button) {
    width: auto;
    min-height: 44px;
    padding: 0 10px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .scene :global(select) {
    min-height: 44px;
    flex: 1;
  }
  .scene :global(.status) {
    max-width: 22%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tabs {
    display: grid;
    gap: 8px;
    padding: 10px;
  }
  .tabs > * {
    min-height: 44px;
  }
  .grid.landscape {
    grid-template-columns: repeat(var(--columns), minmax(96px, 1fr));
    grid-template-rows: repeat(var(--rows), 80px);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 4px 12px 12px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    grid-auto-rows: 54px;
    grid-auto-flow: row dense;
    gap: 8px;
  }
  .cell {
    position: relative;
    min-width: 0;
    min-height: 0;
  }
  .note {
    margin: 10px 2px 0;
    font-size: 11px;
    line-height: 1.4;
    color: var(--faint);
  }
</style>
