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
  }: {
    show: State;
    /** The targets chosen when the picker opens. */
    chosen: Link[];
    title?: string;
    onapply: (links: Link[]) => void;
    onclose: () => void;
  } = $props();

  // A working copy; the caller's list changes only on Apply.
  // svelte-ignore state_referenced_locally
  let picked: Link[] = $state([...chosen]);
  let query = $state("");
  let tab: PickerTab = $state("Tree");
  const tree = $derived(buildTree(show));
  const shownTree = $derived(filterTree(tree, query));
  // svelte-ignore state_referenced_locally
  let opened: Set<string> = $state(expandedFor(buildTree(show), chosen));
  /** While searching, every branch above a match is open (FR-428). */
  const open = $derived(query.trim() === "" ? opened : openAll(shownTree));
  const rows = $derived(visibleRows(shownTree, open));
  const flat = $derived(tab === "Tree" ? [] : flatEntries(show, tab, query, tree));
  const counts = $derived(tabCounts(show));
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
    <strong>{title}</strong>
    <button type="button" class="plain" onclick={() => leave("Close")} aria-label="Close">✕</button>
  </header>
  <!-- svelte-ignore a11y_autofocus -->
  <input
    type="search"
    placeholder="Search name, type, function or address"
    aria-label="Search targets"
    bind:value={query}
    autofocus
  />
  <div class="tabs" role="tablist" aria-label="Show targets as">
    {#each PICKER_TABS as t (t)}
      <button
        type="button"
        role="tab"
        aria-selected={tab === t}
        class={{ on: tab === t }}
        onclick={() => (tab = t)}
      >
        {t}{t === "Tree" ? "" : ` ${counts[t]}`}
      </button>
    {/each}
  </div>
  <div class="tools">
    {#if tab === "Tree"}
      <button type="button" onclick={() => (opened = openAll(tree))}>Open all</button>
      <button type="button" onclick={() => (opened = new Set())}>Close all</button>
    {:else}
      <button type="button" onclick={() => (picked = tickAll(picked, flat, show))}>
        Tick all {flat.length} shown
      </button>
    {/if}
    <button type="button" onclick={() => leave("Untick all")}>Untick all</button>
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
    <span>{summary.text}</span>
    <button type="button" onclick={() => leave("Cancel")}>Cancel</button>
    <button type="button" class="primary" onclick={() => leave("Apply")}> Apply </button>
  </footer>
</div>

<style>
  .tabs,
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tabs button.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .entry {
    display: flex;
    align-items: center;
    min-height: var(--row-h);
  }
  .entry:focus-visible {
    outline: 2px solid var(--accent);
  }
  .twisty {
    width: 24px;
    min-width: 24px;
    padding: 0;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 55%);
    z-index: 40;
  }
  .picker {
    position: fixed;
    z-index: 41;
    inset: 8vh auto auto 50%;
    transform: translateX(-50%);
    width: min(480px, calc(100vw - 2 * var(--pad)));
    max-height: 84vh;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    padding: var(--pad);
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
  }
  header,
  footer {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  header strong,
  footer span {
    flex: 1;
  }
  footer span {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .tree {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    flex: 1;
  }
  .section {
    padding: 8px 0 2px;
    font-size: var(--fs-label);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .entry label {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--gap);
    min-height: var(--row-h);
    cursor: pointer;
  }
  .entry.covered label {
    color: var(--muted);
    opacity: 0.6;
    cursor: default;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    color: var(--muted);
    font-size: var(--fs-label);
    font-variant-numeric: tabular-nums;
  }
  .none {
    color: var(--muted);
    padding: var(--pad) 0;
  }
</style>
