<script lang="ts">
  import { addressText } from "../lib/format";
  // Setup on the phone (board Phone, FR-508, FR-510, FR-512, FR-513): the
  // fixtures under their groups with a search, and a sheet for quick fixes of
  // one fixture. The library, modes and group channels are on a larger screen.
  import { groupColour } from "../lib/groupcolours";
  import { checkAddress, fixtureCount } from "../lib/phone";
  import { fixturesByGroup, locateMessage, quickFixMessages } from "../lib/phonesetup";
  import { arrived, duplicateMessage, placeDuplicates, type Placement } from "../lib/setup";
  import { groupMoveMessages, movedItems, onLongPress } from "../lib/touch";
  import type { FixtureState } from "../protocol/FixtureState";
  import type { ScreenContext } from "../screens/context";
  import PhoneSheet from "./PhoneSheet.svelte";

  let { ctx }: { ctx: ScreenContext } = $props();

  let search = $state("");
  let closed: Record<string, boolean> = $state({});
  const grouped = $derived(fixturesByGroup(ctx.show, search));

  /** The fixture of the quick fix sheet, with what the operator has entered. */
  let fixing:
    { id: number; name: string; universe: string; address: string; group: string } | undefined =
    $state();
  /** Set once the operator saw the warning about shared channels. */
  let asked = $state(false);
  const fixed = $derived(ctx.show.fixtures.find((f) => f.id === fixing?.id));
  const check = $derived(
    fixing
      ? checkAddress(ctx.show, fixing.id, Number(fixing.universe), Number(fixing.address))
      : undefined,
  );
  const locating = $derived(fixing !== undefined && ctx.show.located.includes(fixing.id));

  // @req FR-508
  function open(f: FixtureState) {
    const group = ctx.show.groups.find((g) => g.fixtures.includes(f.id))?.name ?? "";
    fixing = {
      id: f.id,
      name: f.name,
      universe: String(f.universe),
      address: String(f.address),
      group,
    };
    asked = false;
    duplicateError = "";
  }

  // @req FR-508
  function save(event: Event) {
    event.preventDefault();
    if (!fixing || !check || check.kind === "bad") return;
    if (check.kind === "clash" && !asked) {
      asked = true;
      return;
    }
    const fix = {
      name: fixing.name,
      universe: Number(fixing.universe),
      address: Number(fixing.address),
      group: fixing.group === "" ? null : fixing.group,
    };
    for (const m of quickFixMessages(ctx.show, fixing.id, fix, check.kind === "clash")) {
      ctx.send(m);
    }
    fixing = undefined;
  }

  // @req FR-508, FR-215
  function locate() {
    if (!fixing) return;
    ctx.send(locating ? { type: "EndLocate" } : locateMessage(fixing.id));
  }

  /** The copies just sent, to select once they arrive, and why a copy did not fit. */
  let arriving: { placement: Placement; known: Set<number> } | undefined = $state();
  let duplicateError = $state("");

  // @req FR-712
  function duplicate() {
    if (!fixing) return;
    const copies = placeDuplicates(ctx.show, [fixing.id]);
    if (copies.error) {
      duplicateError = copies.error;
      return;
    }
    duplicateError = "";
    arriving = { placement: copies, known: new Set(ctx.show.fixtures.map((f) => f.id)) };
    ctx.send(duplicateMessage(copies));
    fixing = undefined;
  }

  // @req FR-712
  $effect(() => {
    if (!arriving) return;
    const added = arrived(ctx.show, arriving.placement, arriving.known);
    if (added) {
      arriving = undefined;
      ctx.select(added);
    }
  });

  // Fixtures being moved by touch (FR-512, FR-513).
  let moving: { ids: number[]; from: string | null } | undefined = $state();

  // @req FR-512
  function startMove(f: FixtureState, from: string | null) {
    moving = { ids: movedItems(f.id, ctx.selection), from };
  }

  // @req FR-513
  function drop(group: string) {
    if (!moving) return;
    for (const m of groupMoveMessages(ctx.show, moving.ids, moving.from, group)) ctx.send(m);
    moving = undefined;
  }
</script>

<div class="search">
  <!-- @req FR-510 -->
  <input
    class="pfield"
    type="search"
    placeholder="Filter fixtures or groups"
    aria-label="Filter fixtures or groups"
    bind:value={search}
  />
</div>

<div class="scroll">
  {#if moving}
    <!-- @req FR-513 -->
    <div class="banner" role="status">
      <span>
        Move {moving.ids.length}: tap a group header
      </span>
      <button type="button" onclick={() => (moving = undefined)}>Cancel</button>
    </div>
  {/if}
  {#if ctx.show.fixtures.length === 0}
    <p class="empty">No fixtures yet. Add them from the library on a tablet or computer.</p>
  {:else if grouped.length === 0}
    <p class="empty">No fixture matches “{search}”.</p>
  {/if}
  {#each grouped as g (g.group ?? "")}
    {const key = $derived(g.group ?? "")}
    {const shut = $derived(closed[key] === true && search.trim() === "")}
    <button
      type="button"
      class="group"
      aria-expanded={!shut}
      onclick={() => (moving && g.group !== null ? drop(g.group) : (closed[key] = !closed[key]))}
    >
      <span class="chev" aria-hidden="true">{shut ? "▸" : "▾"}</span>
      <span class="swatch" style:background={groupColour(ctx.show, g.group)}></span>
      <strong>{g.group ?? "No group"}</strong>
      <span class="count">{fixtureCount(g.fixtures.length)}</span>
      {#if moving && g.group !== null}<span class="put">Put here</span>{/if}
    </button>
    {#if !shut}
      {#each g.fixtures as f (f.id)}
        <!-- @req US-094, FR-219, FR-512, FR-514 -->
        <button
          type="button"
          class="fixture"
          aria-label={`${f.name}, quick fix`}
          onclick={() => open(f)}
          {@attach onLongPress(() => startMove(f, g.group))}
        >
          <span class="what">
            <span class="name">{f.name}</span>
            <span class="type">{f.type_name} · {f.channels.length} ch</span>
          </span>
          <span class="mono addr">{addressText(f.universe, f.address)}</span>
          <span class="chev" aria-hidden="true">›</span>
        </button>
      {/each}
    {/if}
  {/each}
  <p class="note">
    Quick fixes here. Adding fixtures from the library, modes and group channels are on a tablet or
    computer.
  </p>
</div>

{#if fixing && fixed && check}
  <!-- @req FR-508 -->
  <PhoneSheet
    title={fixed.name}
    sub={`${fixed.type_name} · ${addressText(fixed.universe, fixed.address)}`}
    onclose={() => (fixing = undefined)}
  >
    <form onsubmit={save}>
      <label>
        Name
        <input class="pfield" bind:value={fixing.name} />
      </label>
      <div class="pair">
        <label>
          Universe
          <input class="pfield mono" inputmode="numeric" bind:value={fixing.universe} />
        </label>
        <label>
          Address
          <input
            class={["pfield", "mono", check.kind]}
            inputmode="numeric"
            bind:value={fixing.address}
            oninput={() => (asked = false)}
          />
        </label>
      </div>
      <span class={["warn", check.kind]}>
        {asked && check.kind === "clash"
          ? `Also used by ${check.clashes.join(", ")}. Tap Save again to confirm.`
          : check.text}
      </span>
      <label>
        Group
        <select class="pfield" bind:value={fixing.group}>
          <option value="">No group</option>
          {#each ctx.show.groups as g (g.name)}
            <option value={g.name}>{g.name}</option>
          {/each}
        </select>
      </label>
      <span class="info">{fixed.type_name} · mode and channels on a larger screen</span>
      {#if duplicateError}
        <span class="warn bad" role="alert">{duplicateError}</span>
      {/if}
      <div class="actions">
        <button
          type="button"
          class={["locate", { on: locating }]}
          aria-pressed={locating}
          onclick={locate}
        >
          {locating ? "Locating… tap to stop" : "Locate"}
        </button>
        <!-- @req FR-712 -->
        <button type="button" onclick={duplicate}>Duplicate</button>
        <button type="submit" class="primary" disabled={check.kind === "bad"}>Save</button>
      </div>
    </form>
  </PhoneSheet>
{/if}

<style>
  .search {
    flex-shrink: 0;
    padding: 8px 12px;
  }
  .search input {
    width: 100%;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 12px 12px;
  }
  .empty {
    margin: 12px 2px;
    color: var(--muted);
  }
  .banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 4px;
    padding: 6px 6px 6px 12px;
    border-radius: 10px;
    background: var(--accent-bg);
    color: var(--accent-bright);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .group {
    width: 100%;
    height: 44px;
    justify-content: flex-start;
    gap: 8px;
    padding: 0 2px;
    border: 0;
    background: transparent;
    font-weight: 400;
  }
  .group strong {
    font-size: 14px;
  }
  .chev {
    width: 14px;
    color: var(--muted);
    font-weight: 400;
  }
  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .count {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .put {
    margin-left: auto;
    font-size: var(--fs-small);
    font-weight: 700;
    color: var(--accent-text);
  }
  .fixture {
    width: 100%;
    height: 52px;
    justify-content: flex-start;
    gap: 10px;
    padding: 0 4px 0 24px;
    border: 0;
    border-bottom: 1px solid var(--line-soft);
    border-radius: 0;
    background: transparent;
    text-align: left;
    font-weight: 400;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: 14px;
    font-weight: 600;
  }
  .type {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .addr {
    font-size: 12px;
    color: var(--muted);
  }
  .fixture .chev {
    width: auto;
    color: var(--faint);
  }
  .note {
    margin: 12px 2px 0;
    font-size: 11px;
    line-height: 1.4;
    color: var(--faint);
  }
  form {
    display: flex;
    flex-direction: column;
    flex-wrap: nowrap;
    align-items: stretch;
    gap: 8px;
  }
  form input,
  form select {
    width: 100%;
    font-size: 15px;
  }
  .pair {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr);
    gap: 8px;
  }
  input.bad.bad {
    border-color: var(--blackout-on);
  }
  input.clash.clash {
    border-color: var(--warn-line);
  }
  .warn {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .warn.bad {
    color: var(--danger);
  }
  .warn.clash {
    color: var(--warn-text);
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warn-bg);
  }
  .info {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions button {
    flex: 1;
    height: 48px;
    border-radius: 10px;
    font-size: 14px;
    font-weight: 700;
  }
  .locate {
    border-color: var(--accent-line);
    background: var(--accent-bg);
    color: var(--accent-bright);
  }
  .locate.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
</style>
