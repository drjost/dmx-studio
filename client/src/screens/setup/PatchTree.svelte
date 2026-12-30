<script lang="ts">
  import Confirm from "../../components/Confirm.svelte";
  // The patch as a tree of groups (US-134 to US-137): select fixtures and
  // whole groups, move them by drag and drop or a button in a header, make,
  // rename and delete groups, and see overlaps at a glance.
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { State } from "../../protocol/State";
  import { groupDarkness, isMuted, isSoloed, muteMessage, soloMessage } from "../../lib/mixing";
  import {
    deleteGroupMessages,
    matchingFixtures,
    moveMessages,
    patchTree,
    renameGroupMessage,
    toggleFixture,
    toggleGroup,
    type MoveTarget,
    type Queued,
  } from "../../lib/setup";
  import { movedItems, onLongPress } from "../../lib/touch";
  import { checkName } from "../../lib/palettes";

  let {
    show,
    selection,
    select,
    send,
    onmode,
    channelsOpen = null,
    onchannels,
    compact = false,
    onproperties,
    moving = false,
    onstartmove,
    ondrop,
    onduplicate,
    filter = "",
  }: {
    show: State;
    selection: number[];
    select: (ids: number[]) => void;
    send: (message: ClientMessage) => void;
    /** A library mode dropped on a group, on "No group" or on the new-group area. */
    onmode: (entry: Queued, into: MoveTarget) => void;
    /** The group whose group channels are open beside the patch. */
    channelsOpen?: string | null;
    /** Opens the group channels of a group (FR-356). */
    onchannels?: (group: string) => void;
    /** The tablet rows: tall, two lines, with a ⋯ button for the properties (FR-514, FR-527). */
    compact?: boolean;
    onproperties?: (id: number) => void;
    /** Fixtures are being moved by touch: a tap on a group header puts them there (FR-513). */
    moving?: boolean;
    /** A long press on a row starts moving (FR-512). */
    onstartmove?: (id: number, from: string | null) => void;
    ondrop?: (group: string) => void;
    /** Duplicate in the menu of a fixture row: the row, or the selection it belongs to (FR-712). */
    onduplicate?: (ids: number[]) => void;
    /** The search text of the view bar: only matching fixtures are listed (FR-1092). */
    filter?: string;
  } = $props();

  const tree = $derived(patchTree(show, selection));
  const found = $derived(matchingFixtures(show, filter));
  /** The sections with a listed fixture; without a search every section. */
  // @req FR-1092
  const listed = $derived(
    found === null ? tree : tree.filter((s) => s.fixtures.some((f) => found.has(f.fixture.id))),
  );
  let renaming: { group: string; name: string } | undefined = $state();
  /** The group whose name is a text field in its header (FR-1264). */
  let inline: { group: string; name: string; error?: string | undefined } | undefined = $state();
  let over: string | undefined = $state();
  /** Groups folded in, and the group whose menu is open. */
  let folded = $state(new Set<string>());
  let menu: string | undefined = $state();
  /** The fixture row whose menu is open. */
  let rowMenu: number | undefined = $state();

  /** What Duplicate in the menu of a row copies: the selection if the row is in it, else the row. */
  // @req FR-712
  const duplicated = (id: number) => (selection.includes(id) ? selection : [id]);

  function fold(key: string) {
    const next = new Set(folded);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    folded = next;
  }

  const channelCount = (group: string) =>
    show.group_channels?.find((g) => g.group === group)?.channels.length ?? 0;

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
    if (fixtures) {
      const ids = JSON.parse(fixtures) as number[];
      move(ids, to);
      if (typeof to === "string" || to === null) select(ids);
    } else if (mode) onmode(JSON.parse(mode) as Queued, to);
  }

  // @req FR-531
  function rename(event: SubmitEvent) {
    event.preventDefault();
    if (!renaming) return;
    const message = renameGroupMessage(renaming.group, renaming.name);
    if (message) send(message);
    renaming = undefined;
  }

  // @req FR-1264
  function edit(group: string) {
    inline = { group, name: group };
  }

  /** F2 anywhere on a header, or Enter on the name in it, starts the rename in place. */
  // @req FR-1264
  const renameKeys = (group: string | null) => (header: HTMLElement) => {
    const press = (event: KeyboardEvent) => {
      const onName = (event.target as Element).classList.contains("name");
      if (group === null || inline || renaming) return;
      if (event.key !== "F2" && !(event.key === "Enter" && onName)) return;
      event.preventDefault();
      edit(group);
    };
    header.addEventListener("keydown", press);
    return () => header.removeEventListener("keydown", press);
  };

  /** Renames, or keeps the field open and says why the name is refused. */
  // @req FR-1265, FR-1266
  function finish() {
    if (!inline) return;
    const names = show.groups.map((g) => g.name);
    const { error } = checkName("group", inline.name, inline.group, names);
    if (error) {
      inline.error = error;
      return;
    }
    const message = renameGroupMessage(inline.group, inline.name);
    if (message) send(message);
    inline = undefined;
  }

  // @req FR-1265
  function fieldKey(event: KeyboardEvent) {
    if (event.key !== "Enter" && event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") finish();
    else inline = undefined;
  }

  function selectAll(field: HTMLInputElement) {
    field.focus();
    field.select();
  }

  /** The question asked in the page. */
  let ask = $state<{
    question: string;
    action: string;
    danger?: boolean;
    value?: string;
    yes: (typed: string) => void;
  }>();

  // @req FR-532, FR-1485
  function remove(group: string) {
    const first = deleteGroupMessages(show, group, false);
    ask = {
      question: first.question ?? `Delete the group “${group}”?`,
      action: "Delete",
      danger: true,
      yes: () => {
        for (const message of deleteGroupMessages(show, group, true).messages) send(message);
      },
    };
  }

  /** Selected fixtures outside a section of the fixtures `ids`. */
  const outside = (ids: number[]) =>
    selection.filter((id) => !ids.includes(id) && show.fixtures.some((f) => f.id === id));
</script>

<div class="tree" aria-label="Patch by group">
  <div class={["cols", { hidden: compact }]} aria-hidden="true">
    <span></span><span>Name</span><span>Type</span><span>Mode</span><span>Address</span>
    <span>Note</span>
  </div>
  {#if found !== null && listed.length === 0}
    <p class="nomatch">No fixture matches “{filter.trim()}”.</p>
  {/if}
  {#each listed as section (section.group ?? "")}
    {const key = $derived(section.group ?? "")}
    {const ids = $derived(section.fixtures.map((f) => f.fixture.id))}
    {const away = $derived(outside(ids))}
    {const group = $derived(section.group)}
    {const open = $derived(!folded.has(key))}
    {const dark = $derived(group === null ? null : groupDarkness(show, group))}
    <section
      class={["group", { over: over === key, compact }]}
      style:--group={section.colour}
      aria-label={section.group ?? "No group"}
      ondragover={(e) => dragOver(e, key)}
      ondragleave={() => (over = undefined)}
      ondrop={(e) => drop(e, section.group)}
    >
      <div class={["header", { over: over === key }]} {@attach renameKeys(section.group)}>
        {#if renaming && renaming.group === section.group}
          <form class="rename" onsubmit={rename}>
            <!-- svelte-ignore a11y_autofocus -->
            <input aria-label="Group name" bind:value={renaming.name} autofocus />
            <button type="submit" class="primary">Rename</button>
            <button type="button" onclick={() => (renaming = undefined)}>Cancel</button>
          </form>
        {:else}
          <button
            type="button"
            class="fold"
            aria-expanded={open}
            aria-label={`Open or close ${section.group ?? "No group"}`}
            onclick={() => fold(key)}
          >
            {open ? "▾" : "▸"}
          </button>
          <span class="dot" aria-hidden="true"></span>
          <!-- @req FR-316 -->
          {#if inline && inline.group === section.group}
            <!-- @req FR-1264, FR-1265, FR-1266 -->
            <span class="inline">
              <input
                aria-label="Group name"
                aria-invalid={inline.error !== undefined}
                value={inline.name}
                oninput={(e) => (inline = { group: inline!.group, name: e.currentTarget.value })}
                onkeydown={fieldKey}
                onblur={finish}
                {@attach selectAll}
              />
              {#if inline.error}
                <small role="alert">{inline.error}</small>
              {/if}
            </span>
          {:else}
            <!-- The second click of a double click does not select again. -->
            <button
              type="button"
              class="name"
              title="Select the whole group; press twice to rename"
              onclick={(e) => {
                if (e.detail < 2) select(toggleGroup(show, selection, section.group));
              }}
              ondblclick={() => {
                if (section.group !== null) edit(section.group);
              }}
            >
              {section.group ?? "No group"}
            </button>
          {/if}
          <span class="meta">
            {ids.length}
            {ids.length === 1 ? "fixture" : "fixtures"} · {section.range === ""
              ? "empty"
              : section.range}
          </span>
          {#if dark}
            <!-- @req FR-370 -->
            <span class="silent">{dark}</span>
          {/if}
          <span class="actions">
            {#if moving && group !== null}
              <!-- @req FR-513 -->
              <button type="button" class="move put" onclick={() => ondrop?.(group)}>
                Put here
              </button>
            {/if}
            {#if section.selected > 0}
              <span class="selected-label">{section.selected} selected</span>
            {/if}
            {#if group !== null}
              <!-- @req FR-366, FR-367 -->
              <button
                type="button"
                class={["ms", "mute-toggle", { on: isMuted(show, { kind: "Group", name: group }) }]}
                aria-pressed={isMuted(show, { kind: "Group", name: group })}
                aria-label={`Mute group ${group}`}
                title={isMuted(show, { kind: "Group", name: group })
                  ? "Muted: press to unmute"
                  : "Mute: no light from this group (programming stays)"}
                onclick={() =>
                  send(
                    muteMessage(
                      { kind: "Group", name: group },
                      !isMuted(show, { kind: "Group", name: group }),
                    ),
                  )}
              >
                M
              </button>
              <button
                type="button"
                class={[
                  "ms",
                  "solo-toggle",
                  { on: isSoloed(show, { kind: "Group", name: group }) },
                ]}
                aria-pressed={isSoloed(show, { kind: "Group", name: group })}
                aria-label={`Solo group ${group}`}
                title="Solo: only soloed groups and fixtures give light"
                onclick={() =>
                  send(
                    soloMessage(
                      { kind: "Group", name: group },
                      !isSoloed(show, { kind: "Group", name: group }),
                    ),
                  )}
              >
                S
              </button>
              {#if onchannels}
                <!-- @req FR-356 -->
                <button
                  type="button"
                  class={["channels", { on: channelsOpen === group }]}
                  aria-pressed={channelsOpen === group}
                  title="Group channels and their routing"
                  onclick={() => onchannels(group)}
                >
                  <svg
                    width="14"
                    height="14"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2"
                    aria-hidden="true"
                  >
                    <path d="M6 4v16M12 4v16M18 4v16"></path>
                    <rect x="4" y="13" width="4" height="3" rx="1"></rect>
                    <rect x="10" y="7" width="4" height="3" rx="1"></rect>
                    <rect x="16" y="11" width="4" height="3" rx="1"></rect>
                  </svg>
                  {channelCount(group)}
                  {channelCount(group) === 1 ? "channel" : "channels"}
                </button>
              {/if}
            {/if}
            {#if away.length > 0}
              <!-- @req FR-318 -->
              {#if section.group !== null}
                <button type="button" class="move" onclick={() => move(away, section.group)}>
                  <svg
                    width="14"
                    height="14"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.5"
                    aria-hidden="true"
                  >
                    <path d="M12 5v14M5 12l7 7 7-7"></path>
                  </svg>
                  Move {away.length}
                  {section.selected > 0 ? "more " : ""}here
                </button>
              {:else if away.some((id) => show.groups.some((g) => g.fixtures.includes(id)))}
                <button type="button" class="move" onclick={() => move(away, null)}>
                  Remove {away.length} from group
                </button>
              {/if}
            {/if}
            {#if group !== null}
              <!-- @req FR-531, FR-532 -->
              <button
                type="button"
                class="more"
                aria-label={`Menu of ${group}`}
                aria-expanded={menu === group}
                onclick={() => (menu = menu === group ? undefined : group)}
              >
                ⋯
              </button>
              {#if menu === group}
                <span class="menu" role="menu">
                  <button
                    type="button"
                    role="menuitem"
                    aria-label={`Rename ${group}`}
                    onclick={() => {
                      renaming = { group, name: group };
                      menu = undefined;
                    }}
                  >
                    Rename
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    class="danger"
                    aria-label={`Delete ${group}`}
                    onclick={() => {
                      menu = undefined;
                      remove(group);
                    }}
                  >
                    Delete
                  </button>
                </span>
              {/if}
            {/if}
          </span>
        {/if}
      </div>
      {#if section.fixtures.length === 0}
        <p class="hint drop">
          {over === key
            ? "Drop to put here"
            : section.group === null
              ? "Drag fixtures here to take them out of their group"
              : "Drag fixtures here"}
        </p>
      {:else if open}
        <ul class="rows">
          {#each section.fixtures.filter((r) => found?.has(r.fixture.id) ?? true) as row (row.fixture.id)}
            {const f = $derived(row.fixture)}
            <li class={{ selected: selection.includes(f.id) }}>
              {#if compact}
                <!-- @req FR-315, FR-512, FR-514 -->
                <label class="ctap" {@attach onLongPress(() => onstartmove?.(f.id, section.group))}>
                  <input
                    type="checkbox"
                    checked={selection.includes(f.id)}
                    aria-label={`Select ${f.name}`}
                    onchange={() => select(toggleFixture(selection, f.id))}
                  />
                  <span class="stack">
                    <span class="fixture-name">{f.name}</span>
                    <span class="type">{f.type_name} · {f.channels.length} ch</span>
                  </span>
                  <span class="mono">{row.range}</span>
                </label>
                <button
                  type="button"
                  class="props"
                  aria-label={`Properties of ${f.name}`}
                  onclick={() => onproperties?.(f.id)}
                >
                  ⋯
                </button>
              {:else}
                <!-- @req FR-315, FR-317 -->
                <label class="row" draggable="true" ondragstart={(e) => dragFixture(e, f.id)}>
                  <input
                    type="checkbox"
                    checked={selection.includes(f.id)}
                    aria-label={`Select ${f.name}`}
                    onchange={() => select(toggleFixture(selection, f.id))}
                  />
                  <span class="fixture-name">{f.name}</span>
                  <span class="type">{f.type_name}</span>
                  <span class="mono">{f.channels.length} ch</span>
                  <span class="mono">{row.range}</span>
                  {#if row.note}
                    <!-- @req FR-320 -->
                    <span class={["note", row.note.kind]}>
                      {#if row.note.kind === "same"}
                        Same address as {row.note.others.join(", ")}
                      {:else}
                        Overlaps {row.note.others.join(", ")} · {row.note.shared} ch
                      {/if}
                    </span>
                  {:else}
                    <span></span>
                  {/if}
                </label>
                {#if onduplicate}
                  <!-- @req FR-712 -->
                  <button
                    type="button"
                    class="more row-more"
                    aria-label={`Menu of ${f.name}`}
                    aria-expanded={rowMenu === f.id}
                    onclick={() => (rowMenu = rowMenu === f.id ? undefined : f.id)}
                  >
                    ⋯
                  </button>
                  {#if rowMenu === f.id}
                    {const copies = $derived(duplicated(f.id))}
                    <span class="menu" role="menu" aria-label={`Menu of ${f.name}`}>
                      <button
                        type="button"
                        role="menuitem"
                        title="Ctrl+D"
                        onclick={() => {
                          rowMenu = undefined;
                          onduplicate(copies);
                        }}
                      >
                        {copies.length > 1 ? `Duplicate ${copies.length} selected` : "Duplicate"}
                      </button>
                    </span>
                  {/if}
                {/if}
              {/if}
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
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      aria-hidden="true"
    >
      <path d="M12 5v14M5 12h14"></path>
    </svg>
    <span>Drop fixtures or library modes here for a new group</span>
  </div>
</div>

{#if ask}
  <Confirm
    question={ask.question}
    action={ask.action}
    danger={ask.danger}
    value={ask.value}
    onyes={(typed) => {
      const asked = ask;
      ask = undefined;
      asked?.yes(typed);
    }}
    onno={() => (ask = undefined)}
  />
{/if}

<style>
  /* A double tap renames; it does not zoom. */
  .name {
    touch-action: manipulation;
  }
  .inline {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .inline small {
    color: var(--danger);
  }
  .nomatch {
    margin: 0;
    padding: 16px;
    color: var(--muted);
    font-size: 13px;
  }
  .tree {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .cols,
  .row {
    display: grid;
    grid-template-columns:
      44px minmax(0, 1.6fr) minmax(0, 1.4fr) minmax(0, 0.9fr) minmax(0, 1fr)
      minmax(0, 1.6fr);
    align-items: center;
    padding: 0 8px;
  }
  .cols {
    padding-right: 44px;
    height: 32px;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .cols.hidden {
    display: none;
  }
  .group.compact {
    border-radius: 12px;
  }
  .compact .header {
    min-height: 52px;
    padding: 6px 14px;
  }
  .rows li {
    display: flex;
  }
  .ctap {
    flex: 1;
    min-width: 0;
    flex-direction: row;
    align-items: center;
    gap: 12px;
    height: 52px;
    padding: 0 14px;
    font-size: var(--fs);
    font-weight: 400;
    color: var(--text);
    cursor: pointer;
  }
  .ctap input {
    flex: 0 0 auto;
    width: 20px;
    height: 20px;
    border-radius: 5px;
  }
  .stack {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .stack .fixture-name {
    font-size: 15px;
  }
  .stack .type {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .ctap .mono {
    font-size: 13px;
    color: var(--muted);
  }
  .put {
    font-weight: 700;
  }
  .props {
    flex: 0 0 52px;
    height: 52px;
    padding: 0;
    border: 0;
    border-left: 1px solid var(--line-soft);
    border-radius: 0;
    background: transparent;
    color: var(--muted);
    font-size: 18px;
  }
  .group {
    margin: 0;
    overflow: visible;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 10px;
  }
  .group.over {
    border: 2px solid var(--accent);
  }
  .new.over {
    border-color: var(--accent);
  }
  .header {
    position: relative;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 8px;
    min-height: 48px;
    padding: 6px 8px;
    background: var(--surface-2);
    border-radius: 10px 10px 0 0;
  }
  .header.over {
    background: var(--accent-bg);
  }
  .fold {
    width: 32px;
    min-height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    background: var(--group);
  }
  .name {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-height: 32px;
    padding: 6px 4px;
    font-weight: 700;
    font-size: var(--fs);
    background: transparent;
    border: 0;
    color: var(--text);
  }
  .name:hover {
    text-decoration: underline;
  }
  .silent {
    padding: 3px 7px;
    border-radius: 5px;
    background: var(--warn-bg);
    color: var(--warn-text);
    font-size: 11px;
    font-weight: 700;
  }
  .selected-label {
    font-size: var(--fs-small);
    color: var(--accent-text);
    margin-right: 4px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 6px 8px;
    margin-left: auto;
  }
  .actions button {
    min-height: 36px;
    font-size: var(--fs-button);
  }
  .ms {
    width: 36px;
    padding: 0;
    color: var(--muted);
    font-weight: 800;
  }
  .channels {
    padding: 0 10px;
  }
  .channels.on,
  .more[aria-expanded="true"] {
    background: var(--accent-bg);
    border-color: var(--accent);
  }
  .move {
    padding: 0 12px;
    background: var(--accent-bg);
    border-color: var(--accent-line);
    color: var(--accent-bright);
  }
  .more {
    width: 36px;
    padding: 0;
  }
  .menu {
    position: absolute;
    top: calc(100% - 2px);
    right: 8px;
    z-index: 5;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px;
    background: var(--surface-2);
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
  }
  .menu button {
    justify-content: flex-start;
    border: 0;
    background: transparent;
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
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .drop {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 44px;
    margin: 0;
    border-top: 1px dashed var(--line-strong);
    font-size: 13px;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .rows li {
    position: relative;
    border-top: 1px solid var(--line-soft);
  }
  .row-more {
    align-self: center;
    flex: 0 0 36px;
    min-height: 32px;
    border: 0;
    background: transparent;
    color: var(--muted);
  }
  .rows li.selected {
    background: var(--accent-bg);
  }
  .rows li:hover:not(.selected) {
    background: var(--surface-3);
  }
  .rows li:last-child {
    border-radius: 0 0 10px 10px;
  }
  .row {
    flex: 1;
    flex-direction: row;
    height: var(--row-h);
    min-width: 0;
    gap: 0;
    font-size: var(--fs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
    cursor: pointer;
  }
  .row input {
    justify-self: center;
    width: 18px;
    height: 18px;
  }
  .fixture-name {
    font-weight: 600;
  }
  .type {
    color: var(--label);
  }
  .fixture-name,
  .type,
  .note {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row .mono {
    font-size: 13px;
    color: var(--label);
  }
  .note {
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
  .new {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 52px;
    border: 2px dashed var(--line-strong);
    border-radius: 10px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
