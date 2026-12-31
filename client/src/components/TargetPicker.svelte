<script lang="ts">
  // The target picker (FR-410, FR-426 to FR-434, NFR-048, NFR-049): a modal
  // tree of groups, fixtures and their channels with search, tabs by type and
  // multi-select. What a ticked group or fixture includes is shown ticked and
  // greyed. It changes nothing until the operator chooses Apply. Used by the
  // Link panel of every control.
  import type { Link } from "../protocol/Link";
  import type { State } from "../protocol/State";
  import {
    PICKER_TABS,
    buildEffectTree,
    buildTree,
    coveredBy,
    exitPicker,
    expandedFor,
    filterTree,
    flatEntries,
    linkKey,
    navigate,
    openAll,
    summaryOf,
    tabCounts,
    tickAll,
    toggleTarget,
    visibleRows,
    type PickerExit,
    type PickerTab,
  } from "../lib/targetpicker";

  let {
    show,
    chosen,
    title = "Choose targets",
    onapply,
    onclose,
    colour = false,
    effects = false,
  }: {
    show: State;
    /** The targets chosen when the picker opens. */
    chosen: Link[];
    title?: string;
    onapply: (links: Link[]) => void;
    onclose: () => void;
    /** Whether the colour of a group can be chosen: for a colour picker (FR-726). */
    colour?: boolean;
    /** Whether the picker offers the effect instances alone (FR-1235). */
    effects?: boolean;
  } = $props();

  // A working copy; the caller's list changes only on Apply.
  // svelte-ignore state_referenced_locally
  let picked: Link[] = $state([...chosen]);
  let query = $state("");
  let tab: PickerTab = $state("Tree");
  // @req FR-1235
  const treeOf = () => (effects ? buildEffectTree(show) : buildTree(show, colour));
  const tree = $derived(treeOf());
  const shownTree = $derived(filterTree(tree, query));
  // svelte-ignore state_referenced_locally
  let opened: Set<string> = $state(expandedFor(treeOf(), chosen));
  /** While searching, every branch above a match is open (FR-428). */
  const open = $derived(query.trim() === "" ? opened : openAll(shownTree));
  const rows = $derived(visibleRows(shownTree, open));
  const flat = $derived(tab === "Tree" ? [] : flatEntries(show, tab, query, tree));
  const counts = $derived(tabCounts(show, colour));
  const keys = $derived(new Set(picked.map(linkKey)));
  const summary = $derived(summaryOf(picked, show));
  let focus: string | undefined = $state();
  const focused = $derived(rows.some((r) => r.path === focus) ? focus : rows[0]?.path);

  const includer = (link: Link) => coveredBy(link, picked, show);
  const viaText = (link: Link) => {
    const via = includer(link);
    return via === undefined ? undefined : `included via ${via}`;
  };
  const ticked = (link: Link) => keys.has(linkKey(link)) || includer(link) !== undefined;

  function tick(link: Link) {
    if (includer(link) === undefined) picked = toggleTarget(picked, link);
  }
  function setOpen(path: string, on: boolean) {
    const next = new Set(opened);
    if (on) next.add(path);
    else next.delete(path);
    opened = next;
  }
  function treeKey(event: KeyboardEvent) {
    if (!focused) return;
    const action = navigate(rows, open, focused, event.key);
    if (Object.keys(action).length === 0) return;
    event.preventDefault();
    if ("focus" in action) {
      focus = action.focus;
      queueMicrotask(() => document.getElementById(id(action.focus))?.focus());
    } else if ("open" in action) setOpen(action.open, true);
    else if ("close" in action) setOpen(action.close, false);
    else {
      const row = rows.find((r) => r.path === action.tick);
      if (row) tick(row.node.link);
    }
  }
  const id = (path: string) => `pick-${path.replace(/[^a-zA-Z0-9]/g, "_")}`;

  /** Apply, Cancel, the close button, Escape and "Untick all" (FR-433, FR-434). */
  // @req FR-433, FR-434
  function leave(how: PickerExit) {
    const result = exitPicker(picked, how, show);
    picked = result.picked;
    if (result.targets) onapply(result.targets);
    else if (result.done) onclose();
  }

  function key(event: KeyboardEvent) {
    if (event.key === "Escape") leave("Escape");
    else if (event.key === "Enter" && event.ctrlKey) leave("Apply");
  }
</script>

<svelte:window onkeydown={key} />

<div class="backdrop" role="presentation" onclick={() => leave("Cancel")}></div>
<div class="picker" role="dialog" aria-modal="true" aria-label={title}>
  <header>
    <div class="titles">
      <strong>{title}</strong>
      <span class="sub">
        Tick as many as you like.{effects ? "" : " A ticked group already covers its fixtures."}
      </span>
    </div>
    <button type="button" class="plain" onclick={() => leave("Close")} aria-label="Close">×</button>
  </header>
  <div class="search">
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      aria-hidden="true"
    >
      <circle cx="11" cy="11" r="6"></circle><path d="M20 20l-4.5-4.5"></path>
    </svg>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      type="search"
      placeholder={effects
        ? "Search effects"
        : "Search groups, fixtures, channels, e.g. “dimmer”, “front 2”, “pan”"}
      aria-label="Search targets"
      bind:value={query}
      autofocus
    />
  </div>
  <div class="tabs" role="tablist" aria-label="Show targets as">
    {#each effects ? (["Tree"] as const) : PICKER_TABS as t (t)}
      <button
        type="button"
        role="tab"
        aria-selected={tab === t}
        class={{ on: tab === t }}
        onclick={() => (tab = t)}
      >
        {effects ? "Effects" : t}{#if t !== "Tree"}<span class="count">{counts[t]}</span>{/if}
      </button>
    {/each}
    <span class="spacer"></span>
    {#if tab === "Tree"}
      <button
        type="button"
        class="tool"
        onclick={() => (opened = opened.size >= openAll(tree).size ? new Set() : openAll(tree))}
      >
        {opened.size >= openAll(tree).size ? "Close all" : "Open all"}
      </button>
    {:else}
      <button type="button" class="tool" onclick={() => (picked = tickAll(picked, flat, show))}>
        Tick all {flat.length} shown
      </button>
    {/if}
  </div>

  {#if tab === "Tree"}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <ul
      class="tree"
      role="tree"
      aria-label="Targets"
      aria-multiselectable="true"
      onkeydown={treeKey}
    >
      {#each rows as row, i (row.path)}
        {#if row.depth === 0 && (i === 0 || rows[i - 1]?.path.split("/")[0] !== row.path.split("/")[0])}
          <li class="section" role="presentation">{row.path.split("/")[0]}</li>
        {/if}
        <li
          role="treeitem"
          id={id(row.path)}
          aria-level={row.depth + 1}
          aria-selected={ticked(row.node.link)}
          aria-expanded={row.node.children.length > 0 ? open.has(row.path) : undefined}
          aria-disabled={includer(row.node.link) !== undefined}
          tabindex={focused === row.path ? 0 : -1}
          class={["entry", { covered: includer(row.node.link) !== undefined }]}
          style:padding-left={`${row.depth * 20}px`}
          onfocus={() => (focus = row.path)}
        >
          {#if row.node.children.length > 0}
            <button
              type="button"
              class="plain twisty"
              tabindex="-1"
              aria-label={open.has(row.path) ? "Close" : "Open"}
              onclick={() => setOpen(row.path, !open.has(row.path))}
            >
              {open.has(row.path) ? "▾" : "▸"}
            </button>
          {:else}
            <span class="twisty"></span>
          {/if}
          <label>
            <input
              type="checkbox"
              tabindex="-1"
              checked={ticked(row.node.link)}
              disabled={includer(row.node.link) !== undefined}
              onchange={() => tick(row.node.link)}
            />
            <span class="name">{row.node.label}</span>
            <small>{viaText(row.node.link) ?? row.node.detail}</small>
          </label>
        </li>
      {:else}
        <li class="none">Nothing matches “{query}”.</li>
      {/each}
    </ul>
  {:else}
    <ul class="tree flat">
      {#each flat as entry (entry.key)}
        <li class={["entry", { covered: includer(entry.link) !== undefined }]}>
          <label>
            <input
              type="checkbox"
              checked={ticked(entry.link)}
              disabled={includer(entry.link) !== undefined}
              onchange={() => tick(entry.link)}
            />
            <span class="name">{entry.label}</span>
            <small>{viaText(entry.link) ?? entry.detail}</small>
          </label>
        </li>
      {:else}
        <li class="none">Nothing matches “{query}”.</li>
      {/each}
    </ul>
  {/if}
  <footer>
    <div class="summary">
      <span class="text">{summary.text}</span>
    </div>
    <button type="button" class="quiet" onclick={() => leave("Untick all")}>Untick all</button>
    <button type="button" onclick={() => leave("Cancel")}>Cancel</button>
    <button type="button" class="primary" onclick={() => leave("Apply")}> Apply </button>
  </footer>
</div>

<style>
  /* Board Live: the picker dialog of 760 × 700 (ADR-0090). */
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    z-index: 40;
  }
  .picker {
    position: fixed;
    z-index: 41;
    inset: 50% auto auto 50%;
    transform: translate(-50%, -50%);
    width: min(760px, calc(100vw - 2 * var(--pad)));
    height: min(700px, calc(100vh - 2 * max(var(--pad), var(--msg-h, 0px))));
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: 14px;
    box-shadow: 0 24px 60px var(--shadow);
  }
  header,
  footer {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  header .titles {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  header strong {
    font-size: 16px;
  }
  .sub {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  header .plain {
    width: 36px;
    min-height: 36px;
    padding: 0;
    font-size: 20px;
    color: var(--muted);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 42px;
    padding: 0 10px;
    border: 1px solid var(--accent-line);
    border-radius: 8px;
    background: var(--bg);
    color: var(--muted);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-height: 38px;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: var(--fs);
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .tabs button {
    min-height: 32px;
    padding: 0 12px;
    font-size: var(--fs-small);
    font-weight: 600;
    border-color: var(--line-strong);
    background: var(--surface-2);
    color: var(--muted);
  }
  .tabs button.on {
    background: var(--accent-bg);
    color: var(--text);
  }
  .tabs .count {
    margin-left: 4px;
    color: var(--faint);
  }
  .tabs .tool {
    padding: 0 10px;
    color: var(--text);
  }
  .spacer {
    flex: 1;
  }
  .tree {
    list-style: none;
    margin: 0;
    padding: 4px 0;
    overflow-y: auto;
    flex: 1;
    min-height: 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
  }
  .section {
    padding: 8px 10px 4px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .entry {
    display: flex;
    align-items: center;
    min-height: 38px;
    padding-right: 10px;
  }
  .entry:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .twisty {
    width: 26px;
    min-width: 26px;
    height: 26px;
    min-height: 26px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
  }
  .entry label {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 38px;
    cursor: pointer;
  }
  .entry label input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
  .entry.covered label {
    color: var(--faint);
    cursor: default;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--fs);
    font-weight: 600;
  }
  .entry small {
    margin-left: auto;
    color: var(--muted);
    font-size: 11px;
    font-family: var(--mono);
    white-space: nowrap;
  }
  .none {
    color: var(--muted);
    padding: 24px;
    text-align: center;
    font-size: 13px;
  }
  footer .summary {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  footer .text {
    font-size: 13px;
    font-weight: 600;
  }
  footer .quiet {
    background: transparent;
    border-color: var(--line-strong);
    color: var(--muted);
  }
  footer button {
    min-height: 42px;
  }
</style>
