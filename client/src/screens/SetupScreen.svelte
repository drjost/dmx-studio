<script lang="ts">
  // Setup (ADR-0063): the patch list by group, the fixture library and the
  // property panel; groups and the stage plan below until the Setup step of
  // UI concept 2 replaces them (Q-277). On the phone: the list by group with
  // search and quick fixes (FR-508, FR-510). By touch: long press moves
  // fixtures to a group header, ⋯ opens properties and menus (FR-512..515).
  import Groups from "../Groups.svelte";
  import Library from "../Library.svelte";
  import PatchSheet from "../PatchSheet.svelte";
  import StagePlan from "../StagePlan.svelte";
  import type { FixtureKey } from "../protocol/FixtureKey";
  import type { FixtureState } from "../protocol/FixtureState";
  import type { FixtureType } from "../protocol/FixtureType";
  import { planAdd, type AddPlan } from "../lib/addresses";
  import { typeLabel } from "../lib/fixtures";
  import { fixturesByGroup, locateMessage, quickFixMessages } from "../lib/phonesetup";
  import { toggle } from "../lib/show";
  import { groupMoveMessages, movedItems, onLongPress } from "../lib/touch";
  import Panel from "./Panel.svelte";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();

  const phone = $derived(ctx.layout === "phone");
  let search = $state("");
  const grouped = $derived(fixturesByGroup(ctx.show, search));

  // Adding a fixture from the library.
  let name = $state("");
  let universe = $state(1);
  let address = $state(1);
  let error = $state("");
  let libraryOpen = $state(false);
  let chosen: { type: FixtureType; mode: string; key: FixtureKey | null } | undefined = $state();
  const fixtureType = $derived(chosen?.type);
  // An add that overlaps other fixtures and waits for the operator (FR-002).
  let pending: { plan: AddPlan; count: number } | undefined = $state();

  // The property panel of the selection (US-094).
  let sheetOpen = $state(false);
  const selected = $derived(
    ctx.selection.filter((id) => ctx.show.fixtures.some((f) => f.id === id)),
  );
  const sheetKey = $derived(
    JSON.stringify(
      selected.map((id) => {
        const f = ctx.show.fixtures.find((x) => x.id === id);
        return f
          ? [f.id, f.name, f.mode, f.universe, f.address, f.invert_pan, f.invert_tilt, f.swap]
          : [id];
      }),
    ),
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

  // @req FR-002, FR-003, FR-176
  function add(event: SubmitEvent) {
    event.preventDefault();
    const mode = fixtureType?.modes.find((m) => m.name === chosen?.mode);
    if (!fixtureType || !mode) return;
    error = "";
    const count = mode.channels.length;
    const plan = planAdd(
      ctx.show,
      { name: name || fixtureType.name, typeName: fixtureType.name, mode: mode.name, count },
      universe,
      address,
    );
    if (plan.message?.type === "AddFixture" && chosen?.key) {
      plan.message = { ...plan.message, key: chosen.key };
    }
    if (plan.error) {
      error = plan.error;
    } else if (plan.overlaps.length > 0) {
      pending = { plan, count };
    } else {
      sendAdd(plan, count);
    }
  }

  function sendAdd(plan: AddPlan, count: number) {
    if (plan.message) ctx.send(plan.message);
    address += count;
    name = "";
    pending = undefined;
  }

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

{#if !phone}
  <ul class="stats" aria-label="Overview">
    <li>
      <span class="value">{ctx.show.fixtures.length}</span><span class="key">Fixtures</span>
    </li>
    <li>
      <span class="value">{new Set(ctx.show.fixtures.map((f) => f.universe)).size}</span>
      <span class="key">Universes</span>
    </li>
    <li>
      <span class="value">{ctx.show.fixture_types.length}</span><span class="key">Types</span>
    </li>
  </ul>
  <section>
    <h2>Add fixture</h2>
    <form onsubmit={add}>
      <!-- @req FR-171, FR-172, FR-174 -->
      <label class="wide">
        Type
        <button type="button" onclick={() => (libraryOpen = true)}>
          {chosen
            ? `${typeLabel(chosen.type, [chosen.type])} · ${chosen.mode}`
            : "Choose from library …"}
        </button>
      </label>
      <label class="wide">
        Name <input bind:value={name} placeholder={chosen?.type.name || "name"} />
      </label>
      <label class="number">
        Universe <input type="number" min="1" bind:value={universe} required />
      </label>
      <label class="number">
        Address <input type="number" min="1" max="512" bind:value={address} required />
      </label>
      <button type="submit" class="primary" disabled={!fixtureType}>Add</button>
    </form>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if pending}
      <!-- @req FR-002 -->
      <div class="callout" role="alertdialog" aria-labelledby="overlap-title">
        <strong id="overlap-title">Addresses already in use</strong>
        <p>
          Universe {universe}, address {address} overlaps {pending.plan.overlaps.join(", ")}. Both
          would react to the same channels.
        </p>
        <div class="actions">
          <button type="button" onclick={() => (pending = undefined)}>Cancel</button>
          <button
            type="button"
            class="primary"
            onclick={() => sendAdd(pending!.plan, pending!.count)}
          >
            Add anyway
          </button>
        </div>
      </div>
    {/if}
  </section>
{/if}

<div class="workspace">
  <section class="patch">
    <div class="heading">
      <h2>Fixtures</h2>
      {#if !phone && selected.length > 0}
        <div class="actions">
          <span class="hint">{selected.length} selected</span>
          <button type="button" onclick={() => ctx.select([])}>Clear</button>
          <button type="button" class="primary" onclick={() => (sheetOpen = true)}>
            Settings
          </button>
        </div>
      {/if}
    </div>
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
              {#if phone}
                <button type="button" class="open" onclick={() => properties(f)}>
                  <span class="grow">{f.name}</span>
                  <span class="meta">{f.type_name} · U{f.universe}.{f.address}</span>
                </button>
              {:else}
                <label>
                  <input
                    type="checkbox"
                    checked={ctx.selection.includes(f.id)}
                    onchange={() => ctx.select(toggle(ctx.selection, f.id))}
                  />
                  <span class="grow">{f.name}</span>
                  <span class="meta">
                    {f.type_name} · {f.mode} · U{f.universe}.{f.address}
                  </span>
                </label>
                {#if f.channels.includes("Pan") || f.channels.includes("Tilt")}
                  <!-- @req FR-037 -->
                  {#each [["invert_pan", "Invert pan"], ["invert_tilt", "Invert tilt"], ["swap", "Swap"]] as const as [field, label] (field)}
                    <button
                      type="button"
                      class={["switch", { off: !f[field] }]}
                      aria-pressed={f[field]}
                      aria-label={`${label} of ${f.name}`}
                      onclick={() =>
                        ctx.send({
                          type: "SetOrientation",
                          fixture: f.id,
                          invert_pan: f.invert_pan,
                          invert_tilt: f.invert_tilt,
                          swap: f.swap,
                          [field]: !f[field],
                        })}
                    >
                      {label}
                    </button>
                  {/each}
                {/if}
                <!-- @req FR-214 -->
                <button
                  type="button"
                  aria-label={`Locate ${f.name}`}
                  onclick={() => ctx.send(locateMessage(f.id))}
                >
                  Locate
                </button>
              {/if}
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
  </section>

  {#if libraryOpen}
    <Library
      show={ctx.show}
      send={ctx.send}
      found={ctx.library.found}
      manufacturers={ctx.library.manufacturers}
      opened={ctx.library.opened}
      panel={ctx.panels}
      onchoose={(type, mode, key) => {
        chosen = { type, mode, key };
        libraryOpen = false;
      }}
      onclose={() => (libraryOpen = false)}
    />
  {/if}
  {#if sheetOpen && selected.length > 0}
    {#key sheetKey}
      <PatchSheet
        show={ctx.show}
        selection={selected}
        send={ctx.send}
        panel={ctx.panels}
        close={() => (sheetOpen = false)}
      />
    {/key}
  {/if}
</div>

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

{#if !phone}
  <!-- @req FR-051, FR-052, FR-055, FR-056 -->
  <Groups show={ctx.show} selection={ctx.selection} send={ctx.send} select={ctx.select} />
  <!-- @req FR-034, FR-035 -->
  <StagePlan show={ctx.show} send={ctx.send} />
{/if}

<style>
  .workspace {
    display: flex;
    gap: var(--pad);
    align-items: flex-start;
  }
  .patch {
    flex: 1;
    min-width: 0;
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  .heading h2 {
    margin: 0;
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
  .switch {
    font-weight: 600;
    background: var(--ok-bg);
    border-color: var(--ok-line);
    color: var(--ok);
  }
  .switch.off {
    background: var(--line-strong);
    border-color: var(--muted);
    color: #fff;
  }
  .wide {
    flex: 1 1 9rem;
  }
  .number input {
    width: 5.5rem;
  }
  .fixtures label,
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
