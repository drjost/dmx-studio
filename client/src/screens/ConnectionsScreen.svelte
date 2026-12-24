<script lang="ts">
  // The connection matrix (FR-435 to FR-439, ADR-0063): one row per control,
  // one column per fixture; what a control drives in each cell, what affects
  // a fixture, and everything a control drives. Opened from Live and Setup.
  import {
    conflicts,
    controlDetail,
    fixtureDetail,
    matrixCell,
    matrixRows,
    addressRange,
  } from "../lib/linking";
  import Panel from "./Panel.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();

  let layoutName: string | undefined = $state();
  let page: number | "all" = $state("all");
  let fixture: number | undefined = $state();
  let row: string | undefined = $state();

  const layout = $derived(
    ctx.show.layouts.find((l) => l.name === layoutName) ?? ctx.show.layouts[0],
  );
  const matrix = $derived(layout ? matrixRows(layout, ctx.show, page) : undefined);
  const chosenRow = $derived(matrix?.rows.find((r) => rowKey(r) === row));
  const chosenFixture = $derived(matrix?.fixtures.find((f) => f.id === fixture));

  function pick(kind: "fixture" | "row", value: number | string) {
    if (kind === "fixture") {
      fixture = fixture === value ? undefined : (value as number);
      row = undefined;
    } else {
      row = row === value ? undefined : (value as string);
      fixture = undefined;
    }
  }
  const address = (a: number, f: number) => `${a}.${f}`;
  const rowKey = (r: { pageIndex: number; index: number }) => `${r.pageIndex}/${r.index}`;
</script>

<div class="connections">
  <div class="toolbar">
    {#if ctx.show.layouts.length > 1}
      <label>
        Layout
        <select bind:value={layoutName}>
          {#each ctx.show.layouts as l (l.name)}
            <option value={l.name}>{l.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    <!-- @req FR-435 -->
    {#if layout}
      <label>
        Controls of
        <select
          value={String(page)}
          onchange={(e) => {
            const v = (e.target as HTMLSelectElement).value;
            page = v === "all" ? "all" : Number(v);
          }}
        >
          <option value="all">All pages</option>
          {#each layout.pages as p, i (i)}
            <option value={String(i)}>{p.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    <span class="hint">Choose a control or a fixture to see its channels.</span>
  </div>

  {#if !layout || !matrix || matrix.rows.length === 0}
    <p class="empty">
      No controls yet. Add controls to a page in Live and link them to fixtures; they show up here.
    </p>
  {:else if matrix.fixtures.length === 0}
    <p class="empty">No fixtures yet. Add fixtures in Setup.</p>
  {:else}
    <div class="scroll">
      <!-- @req FR-435, FR-436 -->
      <table class="matrix" aria-label="Connection matrix of controls and fixtures">
        <thead>
          <tr>
            <th scope="col" class="corner">Control</th>
            {#each matrix.fixtures as f (f.id)}
              <th scope="col" class={{ on: fixture === f.id }}>
                <button type="button" class="plain" onclick={() => pick("fixture", f.id)}>
                  {f.name}
                  <small>{addressRange(f)}</small>
                </button>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each matrix.rows as r (rowKey(r))}
            <tr class={{ on: row === rowKey(r) }}>
              <th scope="row">
                <button type="button" class="plain" onclick={() => pick("row", rowKey(r))}>
                  {r.name}
                  <small>{r.kind} · {r.page}</small>
                </button>
              </th>
              {#each matrix.fixtures as f (f.id)}
                <td class={[matrixCell(r, f.id).kind, { on: fixture === f.id }]}>
                  {matrixCell(r, f.id).text}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

{#if matrix && chosenFixture}
  <Panel
    title={`What affects ${chosenFixture.name}`}
    mode={ctx.panels}
    onclose={() => (fixture = undefined)}
  >
    <!-- @req FR-437, FR-438 -->
    {#each conflicts(matrix, chosenFixture.id) as w (w.address)}
      <p class="warning" role="alert">
        Channel {w.address} ({w.function}) is driven by {w.controls.join(" and ")}. {w.rule}
      </p>
    {/each}
    <ul class="detail">
      {#each fixtureDetail(matrix, chosenFixture.id) as d (d.control + d.page)}
        <li>
          <strong>{d.control}</strong>
          <small>{d.kind} · {d.page}</small>
          {#if d.note}
            <span class="alone">{d.note}</span>
          {:else}
            <span>
              {d.channels.map((c) => `${address(c.universe, c.address)} ${c.function}`).join(", ")}
            </span>
          {/if}
        </li>
      {:else}
        <li class="alone">No control reaches this fixture.</li>
      {/each}
    </ul>
  </Panel>
{:else if matrix && chosenRow}
  <Panel
    title={`What ${chosenRow.name} drives`}
    mode={ctx.panels}
    onclose={() => (row = undefined)}
  >
    <!-- @req FR-439 -->
    <ul class="detail">
      {#each controlDetail(chosenRow, matrix) as d (d.fixture)}
        <li>
          <strong>{d.fixture}</strong>
          <small>{d.address}</small>
          {#if d.note}
            <span class="alone">{d.note}</span>
          {:else}
            <span>
              {d.channels.map((c) => `${address(c.universe, c.address)} ${c.function}`).join(", ")}
            </span>
          {/if}
        </li>
      {:else}
        <li class="alone">This control reaches no fixture.</li>
      {/each}
    </ul>
  </Panel>
{/if}

<style>
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
    margin-bottom: var(--gap);
  }
  .hint,
  .empty {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .scroll {
    overflow: auto;
    max-height: calc(100vh - 12rem);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .matrix {
    border-collapse: separate;
    border-spacing: 0;
    font-size: var(--fs-small);
  }
  th,
  td {
    padding: 4px 8px;
    border-bottom: 1px solid var(--line);
    border-right: 1px solid var(--line);
    text-align: center;
    min-width: 4.5rem;
    background: var(--surface);
  }
  thead th {
    position: sticky;
    top: 0;
    z-index: 2;
  }
  tbody th,
  .corner {
    position: sticky;
    left: 0;
    z-index: 1;
    text-align: left;
    min-width: 9rem;
  }
  .corner {
    z-index: 3;
  }
  th button {
    display: flex;
    flex-direction: column;
    align-items: inherit;
    min-height: var(--cell-h);
    width: 100%;
  }
  th small {
    color: var(--muted);
    font-weight: normal;
    font-size: var(--fs-label);
    font-variant-numeric: tabular-nums;
  }
  td.text {
    color: var(--accent);
    font-weight: 600;
  }
  td.dash {
    color: var(--muted);
  }
  th.on,
  tr.on th,
  td.on,
  tr.on td {
    background: var(--surface-raised, var(--surface));
    outline: 1px solid var(--accent);
    outline-offset: -1px;
  }
  .detail {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .detail li {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 10px;
    align-items: baseline;
  }
  .detail small,
  .alone {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .warning {
    margin: 0 0 var(--gap);
    padding: 6px 8px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    font-size: var(--fs-small);
  }
</style>
