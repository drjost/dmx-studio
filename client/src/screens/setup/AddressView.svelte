<script lang="ts">
  // The 512 addresses of a universe (US-139): free, used in the group colour,
  // shared with a pattern and selected outlined; click a cell to select its
  // fixtures, open a fixture below to see its channels.
  import type { NodeList } from "../../protocol/NodeList";
  import { warningText } from "../../lib/nodes";
  import type { State } from "../../protocol/State";
  import {
    addressCells,
    cellSelection,
    channelList,
    groupColour,
    groupOf,
    universeFixtures,
    universeTabs,
  } from "../../lib/setup";

  let {
    show,
    selection,
    select,
    nodes,
    onoutput,
  }: {
    show: State;
    /** The node list, for the warning of FR-090 at the universe (FR-528). */
    nodes?: NodeList;
    selection: number[];
    select: (ids: number[]) => void;
    /** Opens the output settings, for a universe without an output (FR-528). */
    onoutput: () => void;
  } = $props();

  const tabs = $derived(universeTabs(show));
  let universe = $state(1);
  $effect(() => {
    if (!tabs.some((t) => t.universe === universe)) universe = tabs[0]?.universe ?? 1;
  });
  const cells = $derived(addressCells(show, universe, selection));
  const fixtures = $derived(universeFixtures(show, universe));
  let opened = $state(new Set<number>());
  const routed = $derived(
    show.universes.some((u) => u.universe === universe && u.route !== null) &&
      warningText(nodes, universe) === null,
  );

  function toggleOpen(id: number) {
    const next = new Set(opened);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    opened = next;
  }

  const title = (c: (typeof cells)[number]) =>
    `${universe}.${c.address}: ${c.names.length > 0 ? c.names.join(", ") : "free"}`;
</script>

<!-- @req FR-324 -->
<div class="tabs" role="tablist" aria-label="Universes">
  {#each tabs as t (t.universe)}
    <button
      type="button"
      role="tab"
      aria-selected={t.universe === universe}
      onclick={() => (universe = t.universe)}
    >
      Universe {t.universe} · {t.used} used
    </button>
  {/each}
</div>

{#if fixtures.length > 0 && !routed}
  <!-- @req FR-528 -->
  <p class="warning" role="status">
    Universe {universe} has no node: its fixtures get no light.
    <button type="button" onclick={onoutput}>Output settings</button>
  </p>
{/if}

<!-- @req FR-323, FR-325 -->
<div class="cells" role="grid" aria-label={`Addresses of universe ${universe}`}>
  {#each cells as c (c.address)}
    <button
      type="button"
      class={["cell", { used: c.fixtures.length > 0, shared: c.shared, selected: c.selected }]}
      style:--cell={c.colour}
      title={title(c)}
      aria-label={title(c)}
      disabled={c.fixtures.length === 0}
      onclick={() => select(cellSelection(c))}
    >
      {c.address}
    </button>
  {/each}
</div>
<p class="legend hint">
  <span class="cell sample"></span> free
  <span class="cell sample used" style:--cell="var(--info)"></span> used (group colour)
  <span class="cell sample used shared" style:--cell="var(--info)"></span> shared
  <span class="cell sample used selected" style:--cell="var(--info)"></span> selected
</p>

<!-- @req FR-326 -->
<ul class="list">
  {#each fixtures as row (row.fixture.id)}
    {const f = $derived(row.fixture)}
    <li class="fixture">
      <button
        type="button"
        class="open"
        aria-expanded={opened.has(f.id)}
        onclick={() => toggleOpen(f.id)}
      >
        <span class="meta range">{row.range}</span>
        <span class="dot" style:background={groupColour(show, groupOf(show, f.id))}></span>
        <span class="grow">{f.name}</span>
        <span class="meta">{f.type_name} · {f.channels.length} ch</span>
        {#if row.note}
          <span class={["note", row.note.kind]}>
            {row.note.kind === "same" ? "Same address as" : "Overlaps"}
            {row.note.others.join(", ")}
          </span>
        {/if}
      </button>
      {#if opened.has(f.id)}
        <ul class="channels">
          {#each channelList(f) as ch (ch.address)}
            <li><span class="meta range">{universe}.{ch.address}</span> {ch.function}</li>
          {/each}
        </ul>
      {/if}
    </li>
  {:else}
    <li class="empty">No fixture in universe {universe}.</li>
  {/each}
</ul>

<style>
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
    margin-bottom: var(--gap);
  }
  .tabs [aria-selected="true"] {
    border-color: var(--accent);
    color: var(--accent);
  }
  .warning {
    justify-content: space-between;
    padding: 6px 10px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-bg);
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(32, minmax(0, 1fr));
    gap: 2px;
    margin-bottom: var(--gap);
  }
  .cell {
    min-width: 0;
    min-height: 22px;
    padding: 0;
    font-size: 9px;
    color: var(--muted);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 2px;
  }
  .cell.used {
    color: var(--accent-ink);
    background: var(--cell);
    border-color: var(--cell);
  }
  .cell.shared {
    background: repeating-linear-gradient(45deg, var(--cell) 0 3px, var(--danger-line) 3px 6px);
  }
  .cell.selected {
    outline: 2px solid var(--text);
    outline-offset: -1px;
  }
  .cell:disabled {
    opacity: 1;
    cursor: default;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    justify-content: flex-start;
  }
  .sample {
    display: inline-block;
    width: 14px;
    height: 14px;
  }
  .fixture {
    flex-direction: column;
    align-items: stretch;
  }
  .open {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: var(--row-h);
    justify-content: flex-start;
    background: transparent;
    border: 0;
    color: var(--text);
    padding: 0;
    text-align: left;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .range {
    min-width: 6.5em;
    font-variant-numeric: tabular-nums;
  }
  .note {
    font-size: var(--fs-small);
  }
  .note.same {
    color: var(--info);
  }
  .note.overlap {
    color: var(--danger);
  }
  .channels {
    list-style: none;
    margin: 0 0 6px;
    padding: 0 0 0 20px;
  }
  @media (max-width: 700px) {
    .cells {
      grid-template-columns: repeat(16, minmax(0, 1fr));
    }
  }
</style>
