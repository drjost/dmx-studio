<script lang="ts">
  // The patch as a tree of groups (US-134 to US-137): select fixtures and
  // whole groups, move them by drag and drop or a button in a header, make,
  // rename and delete groups, and see overlaps at a glance.
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { State } from "../../protocol/State";
  import { locateMessage } from "../../lib/phonesetup";
  import {
    deleteGroupMessages,
    moveMessages,
    patchTree,
    renameGroupMessage,
    toggleFixture,
    toggleGroup,
    type MoveTarget,
    type Queued,
  } from "../../lib/setup";
  import { movedItems } from "../../lib/touch";

  let {
    show,
    selection,
    select,
    send,
    onmode,
  }: {
    show: State;
    selection: number[];
    select: (ids: number[]) => void;
    send: (message: ClientMessage) => void;
    /** A library mode dropped on a group, on "No group" or on the new-group area. */
    onmode: (entry: Queued, into: MoveTarget) => void;
  } = $props();

  const tree = $derived(patchTree(show, selection));
  let renaming: { group: string; name: string } | undefined = $state();
  let over: string | undefined = $state();

  const FIXTURES = "application/x-dmx-fixtures";
  const MODE = "application/x-dmx-mode";

  function move(ids: number[], to: MoveTarget) {
    for (const message of moveMessages(show, ids, to)) send(message);
  }

  // @req FR-317
  function dragFixture(event: DragEvent, id: number) {
    event.dataTransfer?.setData(FIXTURES, JSON.stringify(movedItems(id, selection)));
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
  }

  function accepts(event: DragEvent): boolean {
    const types = event.dataTransfer?.types ?? [];
    return types.includes(FIXTURES) || types.includes(MODE);
  }

  function dragOver(event: DragEvent, key: string) {
    if (!accepts(event)) return;
    event.preventDefault();
    over = key;
  }

  // @req FR-312, FR-317, FR-319
  function drop(event: DragEvent, to: MoveTarget) {
    event.preventDefault();
    over = undefined;
    const fixtures = event.dataTransfer?.getData(FIXTURES);
    const mode = event.dataTransfer?.getData(MODE);
    if (fixtures) move(JSON.parse(fixtures) as number[], to);
    else if (mode) onmode(JSON.parse(mode) as Queued, to);
  }

  // @req FR-531
  function rename(event: SubmitEvent) {
    event.preventDefault();
    if (!renaming) return;
    const message = renameGroupMessage(renaming.group, renaming.name);
    if (message) send(message);
    renaming = undefined;
  }

  // @req FR-532
  function remove(group: string) {
    const first = deleteGroupMessages(show, group, false);
    if (first.question !== null && !confirm(first.question)) return;
    for (const message of deleteGroupMessages(show, group, true).messages) send(message);
  }

  /** Selected fixtures outside a section of the fixtures `ids`. */
  const outside = (ids: number[]) =>
    selection.filter((id) => !ids.includes(id) && show.fixtures.some((f) => f.id === id));
</script>

<div class="tree" aria-label="Patch by group">
  {#each tree as section (section.group ?? "")}
    {const key = $derived(section.group ?? "")}
    {const ids = $derived(section.fixtures.map((f) => f.fixture.id))}
    {const away = $derived(outside(ids))}
    <section
      class={["group", { over: over === key }]}
      style:--group={section.colour}
      aria-label={section.group ?? "No group"}
      ondragover={(e) => dragOver(e, key)}
      ondragleave={() => (over = undefined)}
      ondrop={(e) => drop(e, section.group)}
    >
      <div class="header">
        <span class="dot" aria-hidden="true"></span>
        {#if renaming && renaming.group === section.group}
          <form class="rename" onsubmit={rename}>
            <!-- svelte-ignore a11y_autofocus -->
            <input aria-label="Group name" bind:value={renaming.name} autofocus />
            <button type="submit" class="primary">Rename</button>
            <button type="button" onclick={() => (renaming = undefined)}>Cancel</button>
          </form>
        {:else}
          <!-- @req FR-316 -->
          <button
            type="button"
            class="name"
            title="Select the whole group"
            onclick={() => select(toggleGroup(show, selection, section.group))}
          >
            {section.group ?? "No group"}
          </button>
          <span class="meta">
            {[
              `${ids.length} ${ids.length === 1 ? "fixture" : "fixtures"}`,
              section.selected > 0 ? `${section.selected} selected` : "",
              section.range,
            ]
              .filter((part) => part !== "")
              .join(" · ")}
          </span>
          <span class="actions">
            {#if away.length > 0}
              <!-- @req FR-318 -->
              {#if section.group !== null}
                <button type="button" onclick={() => move(away, section.group)}>
                  Move {away.length} here
                </button>
              {:else if away.some((id) => show.groups.some((g) => g.fixtures.includes(id)))}
                <button type="button" onclick={() => move(away, null)}>
                  Remove {away.length} from group
                </button>
              {/if}
            {/if}
            {#if section.group !== null}
              {const group = $derived(section.group)}
              <button
                type="button"
                aria-label={`Rename ${group}`}
                onclick={() => (renaming = { group, name: group })}
              >
                Rename
              </button>
              <button
                type="button"
                class="danger"
                aria-label={`Delete ${group}`}
                onclick={() => remove(group)}
              >
                Delete
              </button>
            {/if}
          </span>
        {/if}
      </div>
      {#if section.fixtures.length === 0}
        <p class="hint drop">
          {section.group === null ? "Every fixture is in a group." : "Drop fixtures or modes here."}
        </p>
      {:else}
        <ul class="rows">
          {#each section.fixtures as row (row.fixture.id)}
            {const f = $derived(row.fixture)}
            <li class={{ selected: selection.includes(f.id) }}>
              <!-- @req FR-315, FR-317 -->
              <button
                type="button"
                class="row"
                draggable="true"
                aria-pressed={selection.includes(f.id)}
                ondragstart={(e) => dragFixture(e, f.id)}
                onclick={() => select(toggleFixture(selection, f.id))}
              >
                <span class="fixture-name">{f.name}</span>
                <span class="meta type">{f.type_name}</span>
                <span class="meta">{f.channels.length} ch</span>
                <span class="meta range">{row.range}</span>
                {#if row.note}
                  <!-- @req FR-320 -->
                  <span class={["note", row.note.kind]}>
                    {#if row.note.kind === "same"}
                      Same address as {row.note.others.join(", ")}
                    {:else}
                      Overlaps {row.note.others.join(", ")} · {row.note.shared} ch
                    {/if}
                  </span>
                {/if}
              </button>
              <!-- @req FR-214 -->
              <button
                type="button"
                class="locate"
                aria-label={`Locate ${f.name}`}
                onclick={() => send(locateMessage(f.id))}
              >
                Locate
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/each}
  <!-- @req FR-319 -->
  <div
    class={["new", { over: over === "\u0000new" }]}
    role="group"
    aria-label="New group"
    ondragover={(e) => dragOver(e, "\u0000new")}
    ondragleave={() => (over = undefined)}
    ondrop={(e) => drop(e, { new: true })}
  >
    <span class="hint">Drop here for a new group</span>
    {#if selection.length > 0}
      <button type="button" onclick={() => move(selection, { new: true })}>
        New group from {selection.length}
      </button>
    {/if}
  </div>
</div>

<style>
  .tree {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }
  .group {
    margin: 0;
    background: var(--surface);
    border: 1px solid var(--line);
    border-left: 3px solid var(--group);
    border-radius: var(--radius);
  }
  .group.over,
  .new.over {
    outline: 2px dashed var(--accent);
    outline-offset: -2px;
  }
  .header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
    min-height: var(--row-h);
    padding: 2px 8px;
    border-bottom: 1px solid var(--line);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--group);
  }
  .name {
    font-weight: 600;
    background: transparent;
    border: 0;
    color: var(--text);
    padding: 0 4px;
  }
  .name:hover {
    text-decoration: underline;
  }
  .actions {
    display: flex;
    gap: var(--gap);
    margin-left: auto;
  }
  .rename {
    display: flex;
    gap: var(--gap);
    flex: 1;
  }
  .rename input {
    flex: 1;
  }
  .meta {
    color: var(--muted);
    font-size: var(--fs-small);
    white-space: nowrap;
  }
  .drop {
    padding: 6px 10px;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .rows li {
    display: flex;
    align-items: center;
    border-top: 1px solid var(--line);
  }
  .rows li:first-child {
    border-top: 0;
  }
  .rows li.selected {
    background: var(--accent-bg);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .row {
    flex: 1;
    font-weight: 400;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(8em, 2fr) minmax(6em, 2fr) 3.5em 7.5em minmax(0, 3fr);
    align-items: center;
    gap: 8px;
    min-height: var(--row-h);
    padding: 0 8px;
    text-align: left;
    background: transparent;
    border: 0;
    color: var(--text);
    cursor: grab;
  }
  .fixture-name,
  .type {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .range {
    font-variant-numeric: tabular-nums;
  }
  .note {
    font-size: var(--fs-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note.same {
    color: var(--info);
  }
  .note.overlap {
    color: var(--danger);
  }
  .locate {
    margin-right: 6px;
  }
  .new {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    min-height: var(--row-h);
    padding: 4px 10px;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius);
  }
</style>
