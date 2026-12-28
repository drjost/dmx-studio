<script lang="ts">
  import { addressText } from "../../lib/format";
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
    toggleFixture,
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
    `${addressText(universe, c.address)}: ${c.names.length > 0 ? c.names.join(", ") : "free"}`;
</script>

<!-- @req FR-324 -->
<div class="tabs">
  <div role="tablist" aria-label="Universes" class="tabs">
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
  <span class="spacer"></span>
  <p class="legend">
    <span><i class="swatch shared"></i>shared address</span>
    <span><i class="swatch free"></i>free</span>
  </p>
</div>

{#if fixtures.length > 0 && !routed}
  <!-- @req FR-528 -->
  <p class="warning" role="status">
    Universe {universe} has no node: its fixtures get no light.
    <!-- @req FR-1481 -->
    <button type="button" onclick={onoutput}>Universe settings</button>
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

<!-- @req FR-326 -->
<ul class="rows">
  {#each fixtures as row (row.fixture.id)}
    {const f = $derived(row.fixture)}
    <li class={{ selected: selection.includes(f.id) }}>
      <div class="head">
        <button
          type="button"
          class="fold"
          aria-expanded={opened.has(f.id)}
          aria-label="Show channels"
          onclick={() => toggleOpen(f.id)}
        >
          {opened.has(f.id) ? "▾" : "▸"}
        </button>
        <span class="mono range">{row.range}</span>
        <i class="swatch dot" style:background={groupColour(show, groupOf(show, f.id))}></i>
        <button type="button" class="pick" onclick={() => select(toggleFixture(selection, f.id))}>
          {f.name}
        </button>
        <span class="meta">{f.type_name} · {f.channels.length} ch</span>
        {#if row.note}
          <span class={["note", row.note.kind]}>
            {row.note.kind === "same" ? "Same address as" : "Overlaps"}
            {row.note.others.join(", ")}
          </span>
        {/if}
      </div>
      {#if opened.has(f.id)}
        <ul class="channels">
          {#each channelList(f) as ch (ch.address)}
            <li><span class="mono">{addressText(universe, ch.address)}</span>{ch.function}</li>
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
    gap: 6px;
    align-items: center;
  }
  .spacer {
    flex: 1;
  }
  .tabs button {
    min-height: 36px;
    padding: 0 14px;
    font-size: 13px;
    background: var(--surface-2);
    color: var(--muted);
  }
  .tabs [aria-selected="true"] {
    background: var(--accent-bg);
    border-color: var(--control-line);
    color: var(--text);
  }
  .legend {
    display: flex;
    gap: 14px;
    align-items: center;
  }
  .legend span {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .warning {
    justify-content: space-between;
    padding: 10px 14px;
    border: 1px solid var(--accent-line);
    border-radius: var(--radius);
    background: var(--accent-bg);
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(32, minmax(0, 1fr));
    gap: 2px;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface);
  }
  .cell {
    min-width: 0;
    min-height: 18px;
    height: 18px;
    padding: 0;
    font-size: 0;
    color: transparent;
    background: var(--surface-disc);
    border: 1px solid transparent;
    border-radius: 2px;
  }
  .cell.used {
    background: var(--cell);
  }
  .cell.shared {
    background: repeating-linear-gradient(
      45deg,
      var(--accent-text) 0 3px,
      var(--accent-bg) 3px 6px
    );
  }
  .cell.selected {
    border: 2px solid var(--white);
  }
  .cell:disabled {
    opacity: 1;
    cursor: default;
  }
  .swatch {
    display: inline-block;
    width: 12px;
    height: 12px;
    border-radius: 2px;
  }
  .swatch.free {
    background: var(--surface-disc);
    border: 1px solid var(--line);
  }
  .swatch.shared {
    background: repeating-linear-gradient(
      45deg,
      var(--accent-text) 0 3px,
      var(--accent-bg) 3px 6px
    );
  }
  .rows {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
    background: var(--surface);
  }
  .rows > li {
    flex-direction: column;
    align-items: stretch;
    padding: 0;
    border-top: 1px solid var(--line-soft);
  }
  .rows > li:first-child {
    border-top: 0;
  }
  .rows > li.selected {
    background: var(--accent-bg);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 42px;
    padding: 0 10px;
  }
  .fold {
    width: 30px;
    min-height: 30px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
  }
  .range {
    width: 110px;
    font-size: 13px;
  }
  .swatch.dot {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .pick {
    min-height: 30px;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: var(--fs);
    font-weight: 600;
  }
  .meta {
    font-size: var(--fs-small);
    color: var(--muted);
    font-weight: 400;
  }
  .note {
    margin-left: auto;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .note.same {
    color: var(--accent-text);
  }
  .note.overlap {
    color: var(--warn-text);
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warn-bg);
  }
  .channels {
    list-style: none;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 4px 16px;
    margin: 0;
    padding: 0 10px 12px 160px;
  }
  .channels li {
    font-size: var(--fs-small);
    color: var(--label);
  }
  .channels .mono {
    margin-right: 8px;
    color: var(--muted);
  }
  .empty {
    padding: 12px;
  }
  @media (max-width: 700px) {
    .cells {
      grid-template-columns: repeat(16, minmax(0, 1fr));
    }
  }
</style>
