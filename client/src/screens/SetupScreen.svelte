<script lang="ts">
  import { addressText } from "../lib/format";
  // Setup of UI concept 2 (ADR-0063, ADR-0071, US-130 to US-143): the library
  // tree with a queue of fixtures to add, the patch tree by group with drag
  // and drop, the address overview and the stage plan as views of the same
  // patch, and the property panel of the selection. On the phone: the list by
  // group with search and quick fixes (FR-508, FR-510); by touch: long press
  // moves fixtures to a group header, ⋯ opens properties and menus
  // (FR-512..515).
  import { tick } from "svelte";
  import StagePlan from "../StagePlan.svelte";
  import ViewBar, { type ViewAction } from "../components/ViewBar.svelte";
  import {
    keepSearch,
    panelOpen,
    searchText,
    storePanel,
    storeTab,
    storedTab,
  } from "../lib/viewbar";
  import type { FixtureState } from "../protocol/FixtureState";
  import { fixturesByGroup, locateMessage, quickFixMessages } from "../lib/phonesetup";
  import {
    addMessage,
    arrived,
    dequeue,
    duplicateMessage,
    duplicateShortcut,
    enqueue,
    newGroupName,
    placeDuplicates,
    placeQueue,
    placementSummary,
    queuePreview,
    queueTotals,
    universesWithoutOutput,
    type MoveTarget,
    type Placement,
    type Queued,
  } from "../lib/setup";
  import { moveMessages } from "../lib/setup";
  import { groupMoveMessages, movedItems, onLongPress } from "../lib/touch";
  import Panel from "./Panel.svelte";
  import type { ScreenContext } from "./context";
  import AddressView from "./setup/AddressView.svelte";
  import LibraryTree from "./setup/LibraryTree.svelte";
  import GroupPanel from "./setup/GroupPanel.svelte";
  import PatchTree from "./setup/PatchTree.svelte";
  import PropertyPanel from "./setup/PropertyPanel.svelte";

  let { ctx }: { ctx: ScreenContext } = $props();

  /** Side panels stand beside the patch from 1280 px, below they are drawers (FR-502). */
  const side = $derived(ctx.panels === "side");
  /** The group whose group channels are open (FR-356). */
  let groupOpen: string | null = $state(null);
  const groupExists = $derived(
    groupOpen !== null && ctx.show.groups.some((g) => g.name === groupOpen),
  );

  const phone = $derived(ctx.layout === "phone");
  let search = $state("");
  const grouped = $derived(fixturesByGroup(ctx.show, search));

  /** The views of the same patch (FR-322, FR-527). */
  const VIEWS = ["Fixtures", "Addresses", "Stage plan"] as const;
  let view: (typeof VIEWS)[number] = $state(
    VIEWS.find((v) => v === storedTab("Setup")) ?? "Fixtures",
  );
  // @req FR-1082
  function choose(next: string) {
    view = VIEWS.find((v) => v === next) ?? "Fixtures";
    storeTab("Setup", view);
    // @req FR-911: a later remount must not replay the link after this choice.
    ctx.consumeSection?.();
  }
  // @req FR-911: a plan display links to the Stage plan view.
  // Derived: ctx is new on every update, the link must apply only once (FR-1082).
  const section = $derived(ctx.section);
  $effect(() => {
    const wanted = VIEWS.find((v) => v === section);
    if (wanted) view = wanted;
  });

  // The queue of fixtures to add and where they will go (FR-302 to FR-311).
  let queue: Queued[] = $state([]);
  let libraryOpen = $state(false);
  /** The panels beside the patch, as left on this device (FR-1087). */
  let leftBeside = $state(panelOpen("Setup", "left", true));
  let rightBeside = $state(panelOpen("Setup", "right", true));
  // The search of the patch list (FR-1092).
  const FIND = "Setup/Fixtures";
  let find = $state(searchText(FIND));
  function search_(text: string) {
    find = text;
    keepSearch(FIND, text);
  }
  const selected = $derived(
    ctx.selection.filter((id) => ctx.show.fixtures.some((f) => f.id === id)),
  );
  const plan = $derived(queue.length > 0 ? placeQueue(ctx.show, queue, selected) : undefined);
  const totals = $derived(queueTotals(queue));
  const preview = $derived(queuePreview(plan));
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
  function send(placement: Placement, message = addMessage(placement)) {
    arriving = { placement, known: new Set(ctx.show.fixtures.map((f) => f.id)) };
    unrouted = universesWithoutOutput(ctx.show, placement, ctx.nodes);
    ctx.send(message);
  }

  /** Adds copies of the fixtures `ids` and selects them once they arrive. */
  // @req FR-712
  function duplicate(ids: number[]) {
    const copies = placeDuplicates(ctx.show, ids);
    if (copies.error) {
      dropError = copies.error;
      return;
    }
    dropError = "";
    send(copies, duplicateMessage(copies));
  }

  const mac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.userAgent);

  // @req FR-713
  function onkey(event: KeyboardEvent) {
    if (!duplicateShortcut(event, selected.length, mac)) return;
    event.preventDefault();
    duplicate(selected);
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
    const added = arrived(ctx.show, arriving.placement, arriving.known);
    if (added) {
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

  const libraryShown = $derived(side ? leftBeside : libraryOpen);
  const rightShown = $derived(side ? rightBeside : sheetOpen || groupExists);

  // @req FR-1087
  function showLeft(open: boolean) {
    if (side) {
      leftBeside = open;
      storePanel("Setup", "left", open);
    } else libraryOpen = open;
  }

  // @req FR-1087
  function showRight(open: boolean) {
    if (side) {
      rightBeside = open;
      storePanel("Setup", "right", open);
      return;
    }
    sheetOpen = open;
    if (!open) groupOpen = null;
  }

  // @req FR-1087, FR-1093
  function showProperties() {
    groupOpen = null;
    showRight(true);
  }

  /** Opens or closes the group channels of `group`; a closed panel opens for them. */
  // @req FR-356, FR-1093
  function channels(group: string) {
    if (groupOpen === group && rightShown) {
      groupOpen = null;
      return;
    }
    groupOpen = group;
    if (side) showRight(true);
  }

  // @req FR-1093
  async function addFixtures() {
    showLeft(true);
    await tick();
    document.querySelector<HTMLInputElement>('[aria-label="Search the library"]')?.focus();
  }

  /** Acting on the selection; "New group from" shows only with one. */
  // @req FR-1091, FR-319, FR-214
  const actions = $derived<ViewAction[]>([
    ...(selected.length > 0
      ? [
          {
            label: `New group from ${selected.length}`,
            run: () => {
              for (const message of moveMessages(ctx.show, selected, { new: true })) {
                ctx.send(message);
              }
            },
          },
        ]
      : []),
    {
      label: "Locate",
      disabled: selected.length === 0,
      run: () => ctx.send({ type: "Locate", fixtures: selected }),
    },
  ]);

  // @req FR-1085, FR-1091, FR-712, FR-435
  const rare = $derived<ViewAction[]>([
    {
      label: "Duplicate",
      shortcut: mac ? "⌘D" : "Ctrl+D",
      title: "Duplicate the selected fixtures (Ctrl+D)",
      disabled: selected.length === 0,
      run: () => duplicate(selected),
    },
    { label: "Select none", disabled: selected.length === 0, run: () => ctx.select([]) },
    { label: "Connections", run: () => ctx.open("Signal flow", "Connections") },
  ]);

  /** Properties of a fixture: quick fix on the phone, property panel on wide screens. */
  // @req FR-508, FR-514
  function properties(f: FixtureState) {
    if (phone) {
      const group = ctx.show.groups.find((g) => g.fixtures.includes(f.id))?.name ?? "";
      fixing = { id: f.id, name: f.name, universe: f.universe, address: f.address, group };
    } else {
      if (!ctx.selection.includes(f.id)) ctx.select([f.id]);
      showProperties();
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

<svelte:window onkeydown={onkey} />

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
      <strong>To add · {totals.fixtures} fixtures · {totals.channels} ch</strong>
      {#if queue.length > 0}
        <button type="button" class="ghost" onclick={() => (queue = [])}>Clear</button>
      {/if}
    </div>
    <div class="chips">
      {#if queue.length === 0}
        <span class="hint">Nothing queued yet. Each press adds one fixture, in that order.</span>
      {/if}
      {#each queue as q, i (i)}
        <span class="chip">
          <span class="mono n">{i + 1}</span>
          {q.typeName} · {q.mode}
          <button
            type="button"
            aria-label={`Remove ${q.typeName} ${i + 1} from the queue`}
            onclick={() => (queue = dequeue(queue, i))}
          >
            ×
          </button>
        </span>
      {/each}
    </div>
    {#if plan?.error}
      <p class="error" role="alert">{plan.error}</p>
    {:else}
      <span class="hint">
        {plan ? `Goes ${placementSummary(plan)}. ` : ""}Select a fixture or a group first to add
        there.
      </span>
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
      Add to patch ({preview})
    </button>
  </div>
{/snippet}

{#snippet library(titled: boolean = true)}
  <LibraryTree
    {titled}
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

{#snippet count()}
  <span class="count">{ctx.show.fixtures.length} fixtures · {selected.length} selected</span>
{/snippet}

{#if !phone}
  <div class="setup">
    <!-- @req FR-1080, FR-1090, FR-1091, FR-322, FR-527 -->
    <ViewBar
      label="Setup"
      left={{
        label: `Library${queue.length > 0 ? ` (${queue.length})` : ""}`,
        pressed: libraryShown,
        onToggle: () => showLeft(!libraryShown),
      }}
      tabs={{
        label: "Views of the patch",
        items: VIEWS.map((v) => ({ id: v, label: v })),
        chosen: view,
        onPick: choose,
      }}
      search={view === "Fixtures"
        ? {
            label: "Filter fixtures or groups",
            placeholder: "Filter fixtures or groups",
            value: find,
            oninput: search_,
          }
        : undefined}
      status={count}
      {actions}
      primary={{ label: "+ Add fixtures", run: addFixtures }}
      menu={rare}
      right={[
        {
          label: `Properties${selected.length > 0 ? ` (${selected.length})` : ""}`,
          pressed: rightShown && !groupExists,
          onToggle: () => (groupExists ? showProperties() : showRight(!rightShown)),
        },
      ]}
    />
    <div class="row">
      {#if side}
        <!-- @req FR-1093: hidden, not removed, so that the tree stays as opened. -->
        <aside class="lib" aria-label="Library" hidden={!leftBeside}>
          {@render library()}
        </aside>
      {/if}
      <div class="centre">
        {#if unrouted.length > 0}
          <!-- @req FR-528 -->
          <div class="callout notice" role="status">
            <span>
              {unrouted.length === 1 ? "Universe" : "Universes"}
              {unrouted.join(", ")}
              {unrouted.length === 1 ? "has" : "have"} no node: the added fixtures get no light there.
            </span>
            <button type="button" onclick={() => ctx.open("Settings", "Universes")}>
              Universe settings
            </button>
            <button type="button" onclick={() => (unrouted = [])}>Dismiss</button>
          </div>
        {/if}
        {#if dropError}
          <p class="error" role="alert">{dropError}</p>
        {/if}
        {#if moving}
          <!-- @req FR-513 -->
          <div class="moving banner" role="status">
            <strong>
              Move {moving.ids.length}
              {moving.ids.length === 1 ? "fixture" : "fixtures"}:
            </strong>
            <span>tap a group header to put them there.</span>
            <span class="spacer"></span>
            <button type="button" onclick={() => (moving = undefined)}>Cancel</button>
          </div>
        {/if}
        <div class={["content", { addresses: view === "Addresses" }]}>
          {#if view === "Fixtures"}
            <PatchTree
              show={ctx.show}
              selection={selected}
              select={ctx.select}
              send={ctx.send}
              onmode={addMode}
              channelsOpen={groupExists && rightShown ? groupOpen : null}
              onchannels={channels}
              filter={find}
              compact={!side}
              moving={moving !== undefined}
              onstartmove={(id, from) => {
                const f = ctx.show.fixtures.find((x) => x.id === id);
                if (f) startMove(f, from);
              }}
              ondrop={drop}
              onproperties={(id) => {
                if (!ctx.selection.includes(id)) ctx.select([id]);
                showProperties();
              }}
              onduplicate={duplicate}
            />
          {:else if view === "Addresses"}
            <AddressView
              show={ctx.show}
              selection={selected}
              select={ctx.select}
              nodes={ctx.nodes}
              onoutput={() => ctx.open("Settings", "Universes")}
            />
          {:else}
            <!-- @req FR-034, FR-035, FR-527 -->
            <StagePlan show={ctx.show} send={ctx.send} />
          {/if}
        </div>
      </div>

      {#if side}
        {#if !rightBeside}
          <!-- The right panel is closed. -->
        {:else if groupExists && groupOpen !== null}
          <GroupPanel
            show={ctx.show}
            group={groupOpen}
            send={ctx.send}
            select={ctx.select}
            open={ctx.open}
            mode="side"
            close={() => (groupOpen = null)}
          />
        {:else if selected.length > 0}
          {#key sheetKey}
            <PropertyPanel
              show={ctx.show}
              selection={selected}
              send={ctx.send}
              select={ctx.select}
              mode="side"
              close={() => (sheetOpen = false)}
            />
          {/key}
        {:else}
          <aside class="dock props" aria-label="Properties">
            <div class="dock-head">
              <h2>Properties</h2>
              <span class="sub">Nothing selected</span>
            </div>
            <p class="empty-text">
              Select one or more fixtures. Fields show a value only where all selected fixtures
              share it; otherwise they say “Differs”. A value you enter is set for all of them.
            </p>
          </aside>
        {/if}
      {:else}
        {#if groupExists && groupOpen !== null}
          <GroupPanel
            show={ctx.show}
            group={groupOpen}
            send={ctx.send}
            select={ctx.select}
            open={ctx.open}
            mode={ctx.panels}
            close={() => (groupOpen = null)}
          />
        {:else if sheetOpen && selected.length > 0}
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
        {:else if sheetOpen}
          <Panel title="Properties" mode={ctx.panels} onclose={() => (sheetOpen = false)}>
            <p class="empty-text">Select fixtures in the patch to change them together.</p>
          </Panel>
        {/if}
        {#if libraryOpen}
          <Panel
            title="Library"
            mode={ctx.panels}
            edge="left"
            onclose={() => (libraryOpen = false)}
          >
            {@render library(false)}
          </Panel>
        {/if}
      {/if}
    </div>
  </div>
{/if}

{#if phone}
  <div class="toolbar">
    <!-- @req FR-322, FR-527 -->
    <div class="views" role="tablist" aria-label="Views of the patch">
      {#each VIEWS as v (v)}
        <button type="button" role="tab" aria-selected={view === v} onclick={() => choose(v)}>
          {v}
        </button>
      {/each}
    </div>
    <span class="hint">
      {ctx.show.fixtures.length} fixtures · {new Set(ctx.show.fixtures.map((f) => f.universe)).size}
      universes
    </span>
    <span class="grow"></span>
    <!-- @req FR-435, FR-1276 -->
    <button type="button" class="link" onclick={() => ctx.open("Signal flow", "Connections")}>
      Connections
    </button>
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
      <button type="button" onclick={() => ctx.open("Settings", "Universes")}>
        Universe settings
      </button>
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
            placeholder="Filter fixtures or groups"
            aria-label="Filter fixtures or groups"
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
                      <span class="meta">{f.type_name} · {addressText(f.universe, f.address)}</span>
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
          onoutput={() => ctx.open("Settings", "Universes")}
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
{/if}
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
  .queue {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border-top: 1px solid var(--line);
    background: var(--surface-2);
  }
  .queue-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    font-size: 13px;
  }
  .ghost {
    min-height: 32px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 400;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-height: 112px;
    overflow: auto;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 4px 0 8px;
    border-radius: 6px;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    font-size: var(--fs-small);
  }
  .chip .n {
    color: var(--muted);
  }
  .chip button {
    width: 24px;
    min-height: 24px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--muted);
  }
  .queue .add {
    width: 100%;
    min-height: 44px;
    font-size: var(--fs);
  }
  .setup {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .row {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .lib[hidden] {
    display: none;
  }
  .lib {
    flex: 0 0 320px;
    width: 320px;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
    border-right: 1px solid var(--line);
  }
  .centre {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .spacer {
    flex: 1;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    background: var(--accent-bg);
    border-bottom: 1px solid var(--accent-line);
    font-size: var(--fs);
  }
  .content {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 10px 16px 16px;
  }
  .content.addresses {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px 16px 16px;
  }
  .empty-text {
    margin: 0;
    padding: 24px 16px;
    color: var(--muted);
    font-size: 13px;
    line-height: 1.5;
  }
  .props {
    width: 340px;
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
