<script lang="ts">
  // Live on the phone (board Phone, FR-504 to FR-507): a row of page tabs, the
  // controls of the page in four columns in the page order of the wide layout.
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

  let { ctx }: { ctx: ScreenContext } = $props();

  // @req FR-910
  setContext<OpenView>(OPEN_VIEW, (view, section) => ctx.open(view, section));

  let choice = $state(0);
  const layout: Layout | undefined = $derived.by(() => {
    void choice;
    return chosenLayout(localStorage, ctx.show.layouts);
  });
  let page = $state(0);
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
      ? phoneGrid(shown.controls, (c) =>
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
<div class="tabs noscroll" role="tablist" aria-label="Pages">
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
    <!-- @req FR-1269 -->
    <button type="button" class="step" aria-label="Previous page" onclick={() => step(-1)}>
      ‹
    </button>
    <div class="pagetabs noscroll">
      {#each pageTabs(layout) as { index, name } (name)}
        <button
          type="button"
          role="tab"
          aria-selected={index === current}
          onclick={() => (page = index)}
        >
          {name}
        </button>
      {/each}
    </div>
    <button type="button" class="step" aria-label="Next page" onclick={() => step(1)}>›</button>
  {/if}
  <!-- @req FR-949 -->
  <button
    type="button"
    class="open-palettes"
    aria-haspopup="dialog"
    onclick={() => (palettes = true)}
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
    onclick={() => (tempo = true)}
  >
    Tempo
  </button>
</div>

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
      <div class="grid">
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
      <p class="note">
        Controls follow the order of the page in the wide layout, 4 columns wide. Arrange pages on a
        tablet or computer.
      </p>
    {/if}
  </div>
{/key}

<style>
  .tabs {
    flex-shrink: 0;
    display: flex;
    gap: 6px;
    padding: 8px 12px;
    overflow-x: auto;
  }
  .noscroll {
    scrollbar-width: none;
  }
  .noscroll::-webkit-scrollbar {
    display: none;
  }
  .pagetabs {
    display: flex;
    gap: 6px;
    min-width: 6rem;
    overflow-x: auto;
  }
  .tabs .step {
    min-width: 40px;
    padding: 0 8px;
    font-size: 18px;
  }
  .tabs button {
    flex-shrink: 0;
    height: 40px;
    padding: 0 14px;
    border-radius: 20px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    color: var(--muted);
    font-size: 14px;
    font-weight: 600;
  }
  .tabs button[aria-selected="true"] {
    background: var(--accent-bg);
    color: var(--text);
  }
  .tabs .open-palettes {
    margin-left: auto;
    border-color: var(--accent-line);
    color: var(--accent-text);
  }
  .layouts {
    flex-shrink: 0;
    height: 40px;
    border-radius: 20px;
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
