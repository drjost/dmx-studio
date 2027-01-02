<script lang="ts">
  // The sub-view Connections of Signal flow: the connection matrix (FR-435 to
  // FR-439, ADR-0063, ADR-0137, board Connections): one row per control, one
  // column per fixture; what a control drives in each cell, what affects a
  // fixture, and everything a control drives. It changes nothing in the show
  // (FR-1274). The details sit beside the matrix.
  // @req FR-1273, FR-1274
  import {
    CHIP_COLOURS,
    conflicts,
    controlDetail,
    controlInstances,
    fixtureDetail,
    fixtureInstances,
    matrixCell,
    matrixRows,
    addressRange,
    headerName,
    NO_ADDRESS,
    type ChipKind,
    type MatrixRow,
  } from "./lib/linking";
  import ViewBar, { type ViewTabs } from "./components/ViewBar.svelte";
  import { VIRTUAL } from "./lib/fixtureattributes";
  import { isVirtual, watchMessage } from "./lib/mixing";
  import { panelOpen, storePanel, storeTab, storedTab } from "./lib/viewbar";
  import Panel from "./screens/Panel.svelte";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { State } from "./protocol/State";

  let {
    show,
    send,
    report,
    connected,
    tabs,
    phone = false,
    panels = "drawer",
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    /** The last Signal flow report for what this device watches (ADR-0060). */
    report: FlowReport | undefined;
    connected: boolean;
    /** The sub-views of Signal flow, for the view bar. */
    tabs?: ViewTabs;
    phone?: boolean;
    /** How side panels open (FR-502). */
    panels?: "sheet" | "drawer" | "side";
  } = $props();

  let layoutName: string | undefined = $state();
  // @req FR-1082: the page shown last, kept under the name of the former view.
  const stored = storedTab("Connections");
  let asked: number | "all" = $state(stored === null || stored === "all" ? "all" : Number(stored));
  let fixture: number | undefined = $state();
  let row: string | undefined = $state();

  const layout = $derived(show.layouts.find((l) => l.name === layoutName) ?? show.layouts[0]);
  /** The page shown: all of them where the layout lacks the one asked for. */
  const page = $derived(asked !== "all" && !layout?.pages[asked] ? "all" : asked);
  const matrix = $derived(layout ? matrixRows(layout, show, page) : undefined);
  const chosenRow = $derived(matrix?.rows.find((r) => rowKey(r) === row));
  const chosenFixture = $derived(matrix?.fixtures.find((f) => f.id === fixture));
  /** From 1280 px the details sit beside the matrix, below that they open as a panel (FR-502). */
  const beside = $derived(panels === "side");

  // The mix rules of the channels of the chosen fixture (FR-1480).
  const watched = $derived(chosenFixture?.id);
  $effect(() => {
    if (watched === undefined || !connected) return;
    send(watchMessage({ Fixtures: { fixtures: [watched] } }));
    return () => send(watchMessage(null));
  });
  const ruleOf = (universe: number, address: number) =>
    report?.fixtures
      .find((f) => f.fixture === watched)
      ?.channels.find(
        (c) =>
          c.universe === universe &&
          (address === NO_ADDRESS ? isVirtual(c) : c.addresses.includes(address)),
      )?.mix_rule;
  /** The details beside the matrix as left on this device, and the empty drawer (FR-1087). */
  let besideOpen = $state(panelOpen("Connections", "right", true));
  let drawerOpen = $state(false);
  const drawerShown = $derived(
    drawerOpen || chosenFixture !== undefined || chosenRow !== undefined,
  );
  const detailsShown = $derived(beside ? besideOpen : drawerShown);

  function closeDrawer() {
    fixture = undefined;
    row = undefined;
    drawerOpen = false;
  }

  // @req FR-1087, FR-1275
  function showDetails(open: boolean) {
    if (beside) {
      besideOpen = open;
      storePanel("Connections", "right", open);
    } else if (open) drawerOpen = true;
    else closeDrawer();
  }

  function pickPage(id: string) {
    asked = id === "all" ? "all" : Number(id);
    storeTab("Connections", id);
  }

  function pick(kind: "fixture" | "row", value: number | string) {
    if (kind === "fixture") {
      fixture = fixture === value ? undefined : (value as number);
      row = undefined;
    } else {
      row = row === value ? undefined : (value as string);
      fixture = undefined;
    }
    // A choice opens the details, also when they were closed.
    if (beside && (fixture !== undefined || row !== undefined)) showDetails(true);
    if (!beside) drawerOpen = false;
  }
  const address = (a: number, f: number) => (f === NO_ADDRESS ? VIRTUAL : `${a}.${f}`);
  const rowKey = (r: { pageIndex: number; index: number }) => `${r.pageIndex}/${r.index}`;
  const chip = (kind: ChipKind | undefined) => (kind ? CHIP_COLOURS[kind] : "var(--muted)");
  /** The colour of the mark of a card in the details: the kind of the connection (on one fixture, else the first). */
  const markOf = (r: MatrixRow, on?: number) => {
    const fixtures = on === undefined ? [] : [on];
    fixtures.push(...(matrix?.fixtures.map((f) => f.id) ?? []));
    const cell = fixtures.map((f) => matrixCell(r, f)).find((c) => c.kind === "text");
    return cell ? chip(cell.chip) : "var(--line-strong)";
  };
</script>

<!-- @req FR-435, FR-917: the cells of one row, of a control or an instance. -->
{#snippet cells(r: Parameters<typeof matrixCell>[0])}
  {#each matrix?.fixtures ?? [] as f (f.id)}
    {const cell = $derived(matrixCell(r, f.id))}
    <td class={{ on: fixture === f.id }} title={cell.text}>
      {#if cell.kind === "text"}
        <span class="chip" style:--chip={chip(cell.chip)}>{cell.text}</span>
      {:else if cell.kind === "dash"}
        <span class="dash">–</span>
      {:else}
        <span class="none">·</span>
      {/if}
    </td>
  {/each}
{/snippet}

<!-- @req FR-917: the instances that reach a fixture or a control. -->
{#snippet instanceCards(list: { name: string; definition: string; line?: string }[])}
  {#if list.length > 0}
    <h3>Effects</h3>
    <ul class="detail" aria-label="Effects">
      {#each list as i (i.name)}
        <li class="card">
          <div class="head">
            <span class="mark" style:background={CHIP_COLOURS.Effect}></span>
            <strong>{i.name}</strong>
            <small class="side">Effect · {i.definition}</small>
          </div>
          {#if i.line}
            <span class="line mono">{i.line}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet fixtureDetails()}
  {#if matrix && chosenFixture}
    {const shared = $derived(conflicts(matrix, chosenFixture.id, ruleOf))}
    <!-- @req FR-437, FR-438 -->
    <ul class="detail">
      {#each fixtureDetail(matrix, chosenFixture.id) as d (rowKey(d))}
        {const owner = $derived(matrix.rows.find((r) => rowKey(r) === rowKey(d)))}
        <li class="card">
          <div class="head">
            <span
              class="mark"
              style:background={owner ? markOf(owner, chosenFixture.id) : "var(--line-strong)"}
            ></span>
            <strong>{d.control}</strong>
            <small class="side">{d.kind} · {d.page}</small>
          </div>
          {#if d.note}
            <span class="line alone">{d.note}</span>
          {:else if d.channels.length > 0}
            <span class="line mono">
              {d.channels.map((c) => `${address(c.universe, c.address)} ${c.function}`).join(", ")}
            </span>
          {/if}
          <!-- @req FR-1601 -->
          {#each d.masters ?? [] as line (line)}
            <span class="line">{line}</span>
          {/each}
        </li>
      {:else}
        <li class="alone">No control reaches this fixture.</li>
      {/each}
    </ul>
    {@render instanceCards(
      fixtureInstances(matrix, chosenFixture.id).map((i) => ({
        ...i,
        line:
          i.note ??
          i.channels.map((c) => `${address(c.universe, c.address)} ${c.function}`).join(", "),
      })),
    )}
    {#if shared.length > 0}
      <!-- @req FR-438 -->
      <p class="warning" role="alert">
        {#each shared as w (w.address)}
          {w.function} ({w.address}) is driven by {w.controls.length} controls: {w.controls.join(
            ", ",
          )}.{" "}
          {w.rule}{" "}
        {/each}
      </p>
    {/if}
  {:else if matrix && chosenRow}
    <!-- @req FR-439 -->
    <!-- @req FR-1229 -->
    {#if chosenRow.lines.length > 0}
      <ul class="detail" aria-label="Rows">
        {#each chosenRow.lines as line, i (i)}
          <li class="line">{line}</li>
        {/each}
      </ul>
    {/if}
    <ul class="detail">
      {#each controlDetail(chosenRow, matrix) as d, i (i)}
        <li class="card">
          <div class="head">
            <span class="mark" style:background={markOf(chosenRow)}></span>
            <strong>{d.fixture}</strong>
            <small class="side">address {d.address}</small>
          </div>
          {#if d.note}
            <span class="line alone">{d.note}</span>
          {:else if d.channels.length > 0}
            <span class="line mono">
              {d.channels.map((c) => `${address(c.universe, c.address)} ${c.function}`).join(", ")}
            </span>
          {/if}
          <!-- @req FR-1601 -->
          {#each d.masters ?? [] as line (line)}
            <span class="line">{line}</span>
          {/each}
        </li>
      {:else}
        <li class="alone">This control reaches no fixture.</li>
      {/each}
    </ul>
    {@render instanceCards(controlInstances(chosenRow))}
  {:else}
    <p class="intro">
      Choose a fixture to see every control that affects it, or a control to see which channels it
      drives. A dash means the fixture is in the control's group but has no such channel.
    </p>
  {/if}
{/snippet}

<!-- @req FR-1275: the page and, with more than one, the layout, as drop-downs. -->
{#snippet choices()}
  <label class="pick">
    <span class="visually-hidden">Page</span>
    <select bind:value={() => String(page), pickPage}>
      <option value="all">All</option>
      {#each layout?.pages ?? [] as p, i (i)}
        <option value={String(i)}>{p.name}</option>
      {/each}
    </select>
  </label>
  {#if show.layouts.length > 1}
    <label class="pick">
      <span class="visually-hidden">Layout</span>
      <select bind:value={() => layout?.name, (v) => (layoutName = v)}>
        {#each show.layouts as l (l.name)}
          <option value={l.name}>{l.name}</option>
        {/each}
      </select>
    </label>
  {/if}
{/snippet}

<!-- @req FR-1086, FR-1275 -->
{#snippet legend()}
  <div class="legend" aria-label="Legend">
    {#each Object.entries(CHIP_COLOURS) as [name, colour] (name)}
      <span><span class="mark" style:background={colour}></span>{name}</span>
    {/each}
  </div>
{/snippet}

<div class={["connections", { beside }]}>
  <!-- @req FR-1080, FR-1090, FR-1275, FR-435 -->
  <ViewBar
    label="Signal flow"
    {phone}
    {tabs}
    filters={layout ? choices : undefined}
    help={legend}
    right={[
      {
        label: "Details",
        pressed: detailsShown,
        onToggle: () => showDetails(!detailsShown),
      },
    ]}
  />

  <div class="work">
    <div class="scroll">
      <div class="pad">
        {#if !layout || !matrix || matrix.rows.length + matrix.instances.length === 0}
          <p class="empty">
            No controls yet. Add controls to a page in Live and link them to fixtures; they show up
            here.
          </p>
        {:else if matrix.fixtures.length === 0}
          <p class="empty">No fixtures yet. Add fixtures in Setup.</p>
        {:else}
          <!-- @req FR-435, FR-436 -->
          <table
            class="matrix"
            style:--cols={matrix.fixtures.length}
            aria-label="Connection matrix of controls and fixtures"
          >
            <colgroup>
              <col class="labels" />
              {#each matrix.fixtures as f (f.id)}
                <col class="fixture" />
              {/each}
            </colgroup>
            <thead>
              <tr>
                <th scope="col" class="corner">Control · page</th>
                {#each matrix.fixtures as f (f.id)}
                  <th scope="col" class={["column", { on: fixture === f.id }]}>
                    <button
                      type="button"
                      class="plain"
                      title={`What affects ${f.name}?`}
                      aria-label={`${f.name} ${addressRange(f)}`}
                      onclick={() => pick("fixture", f.id)}
                    >
                      <span class="fname">{headerName(f.name)}</span>
                      <small class="mono">{addressRange(f)}</small>
                    </button>
                  </th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each matrix.rows as r (rowKey(r))}
                <tr class={{ on: row === rowKey(r) }}>
                  <th scope="row">
                    <button
                      type="button"
                      class="plain"
                      title={r.name}
                      onclick={() => pick("row", rowKey(r))}
                    >
                      <strong>{r.name}</strong>
                      <small>{r.kind} · {r.page}</small>
                      <!-- @req FR-1229 -->
                      {#each r.lines as line, i (i)}
                        <small class="linkrow">{line}</small>
                      {/each}
                    </button>
                  </th>
                  {@render cells(r)}
                </tr>
              {/each}
              <!-- @req FR-917 -->
              {#each matrix.instances as i (i.name)}
                <tr>
                  <th scope="row">
                    <div class="instance" title={i.name}>
                      <strong>{i.name}</strong>
                      <small>Effect · {i.definition}</small>
                    </div>
                  </th>
                  {@render cells(i)}
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    </div>
    {#if beside && besideOpen}
      <aside class="details" aria-label="Details">
        <div class="dhead">
          <h2>
            {#if chosenFixture}What affects {chosenFixture.name}{:else if chosenRow}{chosenRow.name}{:else}Details{/if}
          </h2>
          <span class="sub">
            {#if chosenFixture}
              Address {addressRange(chosenFixture)} · {chosenFixture.channels.length} functions
            {:else if chosenRow}
              {chosenRow.kind} · page {chosenRow.page}
            {/if}
          </span>
        </div>
        <div class="dbody">{@render fixtureDetails()}</div>
      </aside>
    {/if}
  </div>
</div>

{#if !beside && drawerShown}
  <Panel
    title={chosenFixture
      ? `What affects ${chosenFixture.name}`
      : chosenRow
        ? `What ${chosenRow.name} drives`
        : "Details"}
    mode={panels}
    onclose={closeDrawer}
  >
    {@render fixtureDetails()}
  </Panel>
{/if}

<style>
  /* The whole of Signal flow, edge to edge like the board. */
  .connections {
    /* Widths of the label column and of one fixture column. */
    --label: 180px;
    --col: 64px;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .connections.beside {
    --label: 220px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .legend > span {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .mark {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .work {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .linkrow {
    display: block;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .scroll {
    flex: 1;
    min-width: 0;
    overflow: auto;
    /* @req FR-1277: on the phone the matrix is scrolled and zoomed by the browser. */
    touch-action: pan-x pan-y pinch-zoom;
  }
  /* The room around the matrix scrolls with it, so that nothing shows beside
     the stuck header and label column. */
  .pad {
    width: fit-content;
    min-width: 100%;
    box-sizing: border-box;
    padding: 12px 16px;
  }
  .empty {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .matrix {
    table-layout: fixed;
    width: calc(var(--label) + var(--cols) * var(--col) + 2px);
    border-collapse: separate;
    border-spacing: 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    font-size: var(--fs-small);
  }
  col.labels {
    width: var(--label);
  }
  col.fixture {
    width: var(--col);
  }
  th,
  td {
    border-bottom: 1px solid var(--line-soft);
    border-right: 1px solid var(--line-soft);
    background: var(--bg);
  }
  td {
    padding: 4px;
    text-align: center;
  }
  thead th {
    position: sticky;
    top: 0;
    z-index: 2;
    padding: 0;
    background: var(--surface-2);
    border-bottom-color: var(--line);
  }
  tbody th,
  .corner {
    position: sticky;
    left: 0;
    z-index: 1;
    padding: 0;
    text-align: left;
    background: var(--surface);
    border-right-color: var(--line);
  }
  .corner {
    z-index: 3;
    padding: 8px 12px;
    vertical-align: bottom;
    background: var(--surface-2);
    color: var(--muted);
    font-weight: 600;
  }
  /* A column is as high as the longest name; its button fills all of it. */
  thead th.column {
    height: 1px;
    vertical-align: bottom;
  }
  thead th button {
    width: 100%;
    height: 100%;
    min-height: 56px;
    padding: 8px 0 6px;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    border: 0;
    border-radius: 0;
    background: transparent;
    font-size: var(--fs-small);
    font-weight: 700;
  }
  /* The name stands upright and reads from bottom to top. */
  .fname {
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    max-height: 220px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    line-height: 1.3;
  }
  thead th small {
    font-size: 10px;
    font-weight: 400;
    white-space: nowrap;
  }
  tbody th button,
  .instance {
    display: flex;
    width: 100%;
    box-sizing: border-box;
    min-height: 44px;
    padding: 4px 12px;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 1px;
    border: 0;
    border-radius: 0;
    background: transparent;
    text-align: left;
    white-space: normal;
  }
  tbody th strong,
  tbody th small {
    max-width: 100%;
    overflow-wrap: anywhere;
  }
  /* @req FR-435: a long control name takes at most two lines. */
  tbody th strong {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    font-size: 13px;
    line-height: 1.3;
  }
  tbody th small {
    font-size: 11px;
    font-weight: 400;
    line-height: 1.3;
  }
  .chip {
    display: inline-block;
    min-width: 44px;
    padding: 3px 4px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--chip) 20%, transparent);
    color: var(--chip);
    max-width: 100%;
    box-sizing: border-box;
    overflow-wrap: anywhere;
    font-size: 11px;
    font-weight: 700;
  }
  .dash {
    color: var(--faint);
    font-weight: 700;
  }
  .none {
    color: var(--line-strong);
  }
  thead th.on,
  tbody tr.on th {
    background: var(--accent-bg);
  }
  td.on,
  tr.on td {
    background: var(--surface-marked);
  }
  .details {
    flex: none;
    width: 330px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--surface);
  }
  .dhead {
    padding: 14px 16px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dhead h2 {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .sub {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .dbody {
    flex: 1;
    overflow: auto;
    padding: 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h3 {
    margin: 4px 0 0;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .intro {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--muted);
  }
  .detail {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--surface-2);
  }
  .card .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .card .head strong {
    min-width: 0;
    overflow-wrap: anywhere;
    font-size: 13px;
  }
  .card .side {
    flex: none;
    max-width: 45%;
    text-align: right;
    margin-left: auto;
    font-size: 11px;
  }
  .line {
    font-size: var(--fs-small);
    color: var(--label);
  }
  .alone {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .warning {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--warn-bg);
    border: 1px solid var(--warn-line);
    color: var(--warn-text);
    font-size: var(--fs-small);
    line-height: 1.45;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .pick select {
    min-height: 36px;
  }
</style>
