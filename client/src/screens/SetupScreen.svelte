<script lang="ts">
  // Setup of UI concept 2 (ADR-0063, ADR-0071, US-130 to US-143): the library
  // tree with a queue of fixtures to add, the patch tree by group with drag
  // and drop, the address overview and the stage plan as views of the same
  // patch, and the property panel of the selection. On the phone: the list by
  // group with search and quick fixes (FR-508, FR-510); by touch: long press
  // moves fixtures to a group header, ⋯ opens properties and menus
  // (FR-512..515).
  import StagePlan from "../StagePlan.svelte";
  import type { FixtureState } from "../protocol/FixtureState";
  import { fixturesByGroup, locateMessage, quickFixMessages } from "../lib/phonesetup";
  import {
    addMessage,
    dequeue,
    enqueue,
    newGroupName,
    placeQueue,
    placementSummary,
    queueTotals,
    universesWithoutOutput,
    type MoveTarget,
    type Placement,
    type Queued,
  } from "../lib/setup";
  import { groupMoveMessages, movedItems, onLongPress } from "../lib/touch";
  import Panel from "./Panel.svelte";
  import type { ScreenContext } from "./context";
  import AddressView from "./setup/AddressView.svelte";
  import LibraryTree from "./setup/LibraryTree.svelte";
  import PatchTree from "./setup/PatchTree.svelte";
  import PropertyPanel from "./setup/PropertyPanel.svelte";

  let { ctx }: { ctx: ScreenContext } = $props();

  const phone = $derived(ctx.layout === "phone");
  let search = $state("");
  const grouped = $derived(fixturesByGroup(ctx.show, search));

  /** The views of the same patch (FR-322, FR-527). */
  const VIEWS = ["Fixtures", "Addresses", "Stage plan"] as const;
  let view: (typeof VIEWS)[number] = $state("Fixtures");

  // The queue of fixtures to add and where they will go (FR-302 to FR-311).
  let queue: Queued[] = $state([]);
  let libraryOpen = $state(false);
  const selected = $derived(
    ctx.selection.filter((id) => ctx.show.fixtures.some((f) => f.id === id)),
  );
  const plan = $derived(queue.length > 0 ? placeQueue(ctx.show, queue, selected) : undefined);
  const totals = $derived(queueTotals(queue));
  /** The fixtures just sent to the server, to select once they arrive (FR-305). */
  let arriving: { placement: Placement; known: Set<number> } | undefined = $state();
  /** Universes without a node that the last added fixtures use (FR-528). */
  let unrouted: number[] = $state([]);

  // @req FR-305, FR-309
  function addQueue() {
    if (!plan || plan.error) return;
    send(plan);
    queue = [];
  }

  // @req FR-305, FR-528
  function send(placement: Placement) {
    arriving = { placement, known: new Set(ctx.show.fixtures.map((f) => f.id)) };
    unrouted = universesWithoutOutput(ctx.show, placement, ctx.nodes);
    ctx.send(addMessage(placement));
  }

  // @req FR-312
  function addMode(entry: Queued, into: MoveTarget) {
    const group =
      into !== null && typeof into === "object" ? newGroupName(ctx.show) : (into ?? null);
    const placement = placeQueue(ctx.show, [entry], [], group);
    if (placement.error) {
      dropError = placement.error;
      return;
    }
    dropError = "";
    send(placement);
  }
  let dropError = $state("");

  // @req FR-305
  // Selects exactly the added fixtures once the server shows them.
  $effect(() => {
    if (!arriving) return;
    const { placement, known } = arriving;
    const added = placement.fixtures.flatMap((p) =>
      ctx.show.fixtures
        .filter(
          (f) =>
            !known.has(f.id) &&
            f.universe === p.universe &&
            f.address === p.address &&
            f.name === p.name,
        )
        .map((f) => f.id),
    );
    if (added.length === placement.fixtures.length) {
      arriving = undefined;
      ctx.select(added);
    }
  });

  // The property panel of the selection (US-094, US-140).
  let sheetOpen = $state(false);
  const sheetKey = $derived(
    JSON.stringify([
      selected.map((id) => {
        const f = ctx.show.fixtures.find((x) => x.id === id);
        return f
          ? [f.id, f.name, f.mode, f.universe, f.address, f.invert_pan, f.invert_tilt, f.swap]
          : [id];
      }),
      ctx.show.groups,
    ]),
  );

  // Quick fix of one fixture on the phone (FR-508).
  let fixing:
    { id: number; name: string; universe: number; address: number; group: string } | undefined =
    $state();

  const fixingName = $derived(
    ctx.show.fixtures.find((x) => x.id === fixing?.id)?.name ?? "Fixture",
  );

  // Fixtures being moved by touch (FR-512, FR-513), and the open group menu (FR-514, FR-515).
  let moving: { ids: number[]; from: string | null } | undefined = $state();
  let menu: string | undefined = $state();

  /** Properties of a fixture: quick fix on the phone, property panel on wide screens. */
  // @req FR-508, FR-514
  function properties(f: FixtureState) {
    if (phone) {
      const group = ctx.show.groups.find((g) => g.fixtures.includes(f.id))?.name ?? "";
      fixing = { id: f.id, name: f.name, universe: f.universe, address: f.address, group };
    } else {
      if (!ctx.selection.includes(f.id)) ctx.select([f.id]);
      sheetOpen = true;
    }
  }

  // @req FR-508
  function applyFix(event: SubmitEvent) {
    event.preventDefault();
    if (!fixing) return;
    const fix = { ...fixing, group: fixing.group === "" ? null : fixing.group };
    for (const message of quickFixMessages(ctx.show, fixing.id, fix)) ctx.send(message);
    fixing = undefined;
  }

  // @req FR-512
  function startMove(f: FixtureState, from: string | null) {
    moving = { ids: movedItems(f.id, ctx.selection), from };
    menu = undefined;
  }

  // @req FR-513
  function drop(group: string) {
    if (!moving) return;
    for (const message of groupMoveMessages(ctx.show, moving.ids, moving.from, group)) {
      ctx.send(message);
    }
    moving = undefined;
  }

  function openMenu(group: string, event?: Event) {
    event?.preventDefault();
    menu = menu === group ? undefined : group;
  }

  function contextMenu(f: FixtureState, event: MouseEvent) {
    event.preventDefault();
    properties(f);
  }
</script>

{#snippet header(group: string, ids: number[])}
  <!-- @req FR-513, FR-514, FR-515 -->
  <div
    class={["header", { target: moving !== undefined }]}
    role="presentation"
    oncontextmenu={(e) => openMenu(group, e)}
    {@attach onLongPress(() => {
      if (!moving) openMenu(group);
    })}
  >
    {#if moving}
      <button type="button" class="drop" onclick={() => drop(group)}>
        Move to {group}
      </button>
    {:else}
      <h3>{group} <small>{ids.length}</small></h3>
    {/if}
    <button
      type="button"
      class="dots"
      aria-label={`Menu of ${group}`}
      onclick={() => openMenu(group)}
    >
      ⋯
    </button>
  </div>
  {#if menu === group}
    <div class="menu" role="menu" aria-label={`Menu of ${group}`}>
      <button
        type="button"
        role="menuitem"
        onclick={() => {
          ctx.select(ids);
          menu = undefined;
        }}
      >
        Select fixtures
      </button>
      <button
        type="button"
        role="menuitem"
        onclick={() => {
          ctx.send({ type: "Locate", fixtures: ids });
          menu = undefined;
        }}
      >
        Locate
      </button>
    </div>
  {/if}
{/snippet}

{#snippet queueBox()}
  <!-- @req FR-303, FR-304, FR-305, FR-309 -->
  <div class="queue" aria-label="To add">
    <div class="queue-head">
      <h3>To add</h3>
      <span class="meta">{totals.fixtures} fixtures · {totals.channels} ch</span>
      {#if queue.length > 0}
        <button type="button" onclick={() => (queue = [])}>Clear</button>
      {/if}
    </div>
    {#if queue.length === 0}
      <p class="hint">Click modes in the library to queue fixtures.</p>
    {:else}
      <ol class="list">
        {#each queue as q, i (i)}
          <li>
            <span class="meta">{i + 1}</span>
            <span class="grow">{q.typeName}</span>
            <span class="meta">{q.mode}</span>
            <button
              type="button"
              aria-label={`Remove ${q.typeName} ${i + 1} from the queue`}
              onclick={() => (queue = dequeue(queue, i))}
            >
              ×
            </button>
          </li>
        {/each}
      </ol>
      {#if plan?.error}
        <p class="error" role="alert">{plan.error}</p>
      {:else if plan}
        <p class="hint">Goes to {placementSummary(plan)}.</p>
      {/if}
      <button
        type="button"
        class="primary add"
        disabled={!plan || plan.error !== null}
        onclick={() => {
          addQueue();
          libraryOpen = false;
        }}
      >
        Add {queue.length} to patch
      </button>
    {/if}
  </div>
{/snippet}

{#snippet library()}
  <LibraryTree
    show={ctx.show}
    send={ctx.send}
    found={ctx.library.found}
    manufacturers={ctx.library.manufacturers}
    opened={ctx.library.opened}
    {queue}
    onqueue={(entry) => (queue = enqueue(queue, entry))}
  />
  {@render queueBox()}
{/snippet}

<div class="toolbar">
  <!-- @req FR-322, FR-527 -->
  <div class="views" role="tablist" aria-label="Views of the patch">
    {#each VIEWS as v (v)}
      <button type="button" role="tab" aria-selected={view === v} onclick={() => (view = v)}>
        {v}
      </button>
    {/each}
  </div>
  <span class="hint">
    {ctx.show.fixtures.length} fixtures · {new Set(ctx.show.fixtures.map((f) => f.universe)).size}
    universes
  </span>
  <span class="grow"></span>
  <!-- @req FR-435 -->
  <button type="button" onclick={() => ctx.open("Connections")}>Connections</button>
  {#if selected.length > 0}
    <span class="hint">{selected.length} selected</span>
    <button type="button" onclick={() => ctx.select([])}>Clear</button>
    <button type="button" class="primary" onclick={() => (sheetOpen = true)}>Properties</button>
  {/if}
  {#if phone}
    <button type="button" onclick={() => (libraryOpen = true)}>
      Add fixtures{queue.length > 0 ? ` (${queue.length})` : ""}
    </button>
  {/if}
</div>

{#if unrouted.length > 0}
  <!-- @req FR-528 -->
  <div class="callout notice" role="status">
    <span>
      {unrouted.length === 1 ? "Universe" : "Universes"}
      {unrouted.join(", ")}
      {unrouted.length === 1 ? "has" : "have"} no node: the added fixtures get no light there.
    </span>
    <button type="button" onclick={() => ctx.open("Settings", "Output")}>Output settings</button>
    <button type="button" onclick={() => (unrouted = [])}>Dismiss</button>
  </div>
{/if}
{#if dropError}
  <p class="error" role="alert">{dropError}</p>
{/if}

<div class={["workspace", { phone }]}>
  {#if !phone}
    <aside class="library" aria-label="Library">
      <h2>Library</h2>
      {@render library()}
    </aside>
  {/if}
  <section class="patch">
    {#if view === "Fixtures"}
      {#if phone}
        <!-- @req FR-510 -->
        <input
          class="search"
          type="search"
          placeholder="Search name or type"
          aria-label="Search fixtures"
          bind:value={search}
        />
        {#if moving}
          <!-- @req FR-513 -->
          <div class="callout moving" role="status">
            <span>
              Moving {moving.ids.length}
              {moving.ids.length === 1 ? "fixture" : "fixtures"}: tap a group header.
            </span>
            <button type="button" onclick={() => (moving = undefined)}>Cancel</button>
          </div>
        {/if}
        {#if ctx.show.fixtures.length === 0}
          <p class="empty">No fixtures yet.</p>
        {:else if grouped.length === 0}
          <p class="empty">No fixture matches “{search}”.</p>
        {/if}
        {#each grouped as g (g.group ?? "")}
          <div class="group">
            {#if g.group !== null}
              {@render header(
                g.group,
                g.fixtures.map((f) => f.id),
              )}
            {:else}
              <div class="header"><h3>No group <small>{g.fixtures.length}</small></h3></div>
            {/if}
            <ul class="list fixtures">
              {#each g.fixtures as f (f.id)}
                <!-- @req US-094, FR-219, FR-512 -->
                <li
                  class={{ selected: ctx.selection.includes(f.id) }}
                  oncontextmenu={(e) => contextMenu(f, e)}
                  {@attach onLongPress(() => startMove(f, g.group))}
                >
                  <button type="button" class="open" onclick={() => properties(f)}>
                    <span class="grow">{f.name}</span>
                    <span class="meta">{f.type_name} · U{f.universe}.{f.address}</span>
                  </button>
                  <!-- @req FR-514 -->
                  <button
                    type="button"
                    class="dots"
                    aria-label={`Properties of ${f.name}`}
                    onclick={() => properties(f)}
                  >
                    ⋯
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
      {:else}
        <PatchTree
          show={ctx.show}
          selection={selected}
          select={ctx.select}
          send={ctx.send}
          onmode={addMode}
        />
      {/if}
    {:else if view === "Addresses"}
      <AddressView
        show={ctx.show}
        selection={selected}
        select={ctx.select}
        nodes={ctx.nodes}
        onoutput={() => ctx.open("Settings", "Output")}
      />
    {:else}
      <!-- @req FR-034, FR-035, FR-527 -->
      <StagePlan show={ctx.show} send={ctx.send} />
    {/if}
  </section>

  {#if sheetOpen && selected.length > 0}
    {#key sheetKey}
      <PropertyPanel
        show={ctx.show}
        selection={selected}
        send={ctx.send}
        select={ctx.select}
        mode={ctx.panels}
        close={() => (sheetOpen = false)}
      />
    {/key}
  {/if}
</div>

{#if phone && libraryOpen}
  <Panel title="Add fixtures" mode="sheet" onclose={() => (libraryOpen = false)}>
    {@render library()}
  </Panel>
{/if}

{#if fixing}
  <Panel title={fixingName} mode="sheet" onclose={() => (fixing = undefined)}>
    <!-- @req FR-508 -->
    <form class="fix" onsubmit={applyFix}>
      <label class="wide">Name <input bind:value={fixing.name} required /></label>
      <label class="number">
        Universe <input type="number" min="1" bind:value={fixing.universe} required />
      </label>
      <label class="number">
        Address <input type="number" min="1" max="512" bind:value={fixing.address} required />
      </label>
      <label class="wide">
        Group
        <select bind:value={fixing.group}>
          <option value="">No group</option>
          {#each ctx.show.groups as g (g.name)}
            <option value={g.name}>{g.name}</option>
          {/each}
        </select>
      </label>
      <div class="actions">
        <button type="button" onclick={() => ctx.send(locateMessage(fixing!.id))}>Locate</button>
        <button type="submit" class="primary">Apply</button>
      </div>
    </form>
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
  .toolbar .grow {
    flex: 1;
  }
  .views {
    display: flex;
    gap: 2px;
  }
  .views [aria-selected="true"] {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--accent-bg);
  }
  .notice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
  }
  .notice span {
    flex: 1;
  }
  .workspace {
    display: flex;
    gap: var(--pad);
    align-items: flex-start;
  }
  .library {
    flex: 0 0 280px;
    position: sticky;
    top: 0;
    max-height: calc(100dvh - 140px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }
  .library h2 {
    margin: 0;
  }
  .queue {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    padding: 8px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .queue-head {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  .queue-head h3 {
    margin: 0;
    flex: 1;
  }
  .queue .list {
    max-height: 240px;
    overflow-y: auto;
  }
  .queue .add {
    width: 100%;
  }
  .patch {
    flex: 1;
    min-width: 0;
  }
  .search {
    width: 100%;
    margin: var(--gap) 0;
  }
  .moving {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    min-height: var(--row-h);
  }
  .header h3 {
    margin: var(--gap) 0;
  }
  .header.target {
    outline: 1px dashed var(--accent);
    outline-offset: -1px;
    border-radius: var(--radius);
  }
  .drop {
    flex: 1;
    justify-content: flex-start;
    border-color: var(--accent);
    color: var(--accent);
  }
  .menu {
    display: flex;
    gap: var(--gap);
    margin-bottom: var(--gap);
  }
  .group + .group {
    margin-top: var(--gap);
  }
  .wide {
    flex: 1 1 9rem;
  }
  .number input {
    width: 5.5rem;
  }
  .fixtures .open {
    flex: 1;
    min-width: 0;
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: var(--fs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
    cursor: pointer;
  }
  .fixtures .open {
    justify-content: flex-start;
    background: transparent;
    border: 0;
    text-align: left;
  }
  .fixtures li.selected {
    background: var(--accent-bg);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .fix {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
  }
  .fix .actions {
    display: flex;
    gap: var(--gap);
    width: 100%;
    justify-content: flex-end;
  }
  .error {
    margin-top: var(--gap);
  }
</style>
